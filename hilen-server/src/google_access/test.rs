//! The Google access routes from the first page to a renewed token, against
//! a small server that stands in for Google. It runs on a SQLite file, and on
//! a Postgres when one is at hand, see `auth/store_test.rs` for the command.

use std::{
    env::temp_dir,
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result};
use axum::{
    Json, Router,
    body::Body,
    extract::State,
    http::{
        Request, StatusCode,
        header::{CONTENT_TYPE, LOCATION},
    },
    response::{IntoResponse, Response},
    routing::post,
    serve,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hilen_session::DeviceKey;
use http_body_util::BodyExt;
use reqwest::Url;
use serde::Deserialize;
use serde_json::{from_slice, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use tokio::{net::TcpListener, spawn};
use tower::ServiceExt;

use crate::{
    Db,
    auth::{hand_back::HandBack, session::new_token, store::on_db, store_test::on_empty_postgres},
    build_sqlite,
    google_access::{GoogleAccessConfig, GoogleAccessState, google_access_routes, migrate, wire::Granted},
};

const CALENDAR: &str = "https://www.googleapis.com/auth/calendar";
const APPDATA: &str = "https://www.googleapis.com/auth/drive.appdata";
/// The port of `127.0.0.1` the app of a test listens on. Nothing listens
/// there, the test reads the code from the address the browser is sent to.
const PORT: u16 = 51234;

/// Every form body the stand in got.
type Received = Arc<Mutex<Vec<String>>>;

fn id_token(subject: &str, email: &str) -> String {
    let claims = json!({ "sub": subject, "email": email, "email_verified": true, "name": "Ana" });
    format!("header.{}.signature", URL_SAFE_NO_PAD.encode(claims.to_string()))
}

/// A code or a refresh token names the account it stands for, `main` or
/// `linked`. The refresh token `revoked` is refused the way Google does it.
async fn token(State(received): State<Received>, body: String) -> Response {
    received.lock().expect("the test lock").push(body.clone());

    if body.contains("refresh_token=revoked") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "invalid_grant",
                "error_description": "Token has been expired or revoked.",
            })),
        )
            .into_response();
    }

    let (subject, email, scope) = if body.contains("main") {
        (
            "sub-main",
            "ana@example.com",
            format!("openid {CALENDAR} {APPDATA}"),
        )
    } else {
        ("sub-linked", "work@example.com", format!("openid {CALENDAR}"))
    };

    if body.contains("grant_type=refresh_token") {
        return Json(json!({
            "access_token": format!("access-2-{subject}"),
            "expires_in": 3599,
            "id_token": id_token(subject, email),
        }))
        .into_response();
    }

    Json(json!({
        "access_token": format!("access-1-{subject}"),
        "refresh_token": format!("refresh-1-{subject}"),
        "expires_in": 3599,
        "scope": scope,
        "id_token": id_token(subject, email),
    }))
    .into_response()
}

/// Google answers a revoke of a token it does not know with `invalid_token`.
async fn revoke(State(received): State<Received>, body: String) -> Response {
    received.lock().expect("the test lock").push(body.clone());
    if body.contains("token=unknown") {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_token" }))).into_response();
    }
    StatusCode::OK.into_response()
}

async fn fake_google(received: Received) -> Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let origin = format!("http://{}", listener.local_addr()?);
    let app = Router::new()
        .route("/token", post(token))
        .route("/revoke", post(revoke))
        .with_state(received);
    spawn(async move {
        if let Err(error) = serve(listener, app).await {
            eprintln!("the stand in for Google stopped: {error}");
        }
    });
    Ok(origin)
}

async fn body_of(response: Response) -> Result<Vec<u8>> {
    Ok(response.into_body().collect().await?.to_bytes().to_vec())
}

fn post_json(uri: &str, body: &serde_json::Value) -> Result<Request<Body>> {
    Ok(Request::builder()
        .method("POST")
        .uri(uri)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))?)
}

async fn get(app: &Router, uri: &str) -> Result<Response> {
    Ok(app.clone().oneshot(Request::builder().uri(uri).body(Body::empty())?).await?)
}

fn location(response: &Response) -> Result<Url> {
    Ok(Url::parse(
        response
            .headers()
            .get(LOCATION)
            .context("the answer sends the browser nowhere")?
            .to_str()?,
    )?)
}

fn query_value(url: &Url, name: &str) -> Result<String> {
    Ok(url
        .query_pairs()
        .find(|(key, _)| key == name)
        .with_context(|| format!("{url} has no {name}"))?
        .1
        .into_owned())
}

#[derive(Deserialize)]
struct Poll {
    status: String,
    sealed: Option<String>,
}

async fn poll(app: &Router, verifier: &str, code: &str) -> Result<Poll> {
    let response = app
        .clone()
        .oneshot(post_json(
            "/google/poll",
            &json!({ "verifier": verifier, "code": code }),
        )?)
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    Ok(from_slice(&body_of(response).await?)?)
}

/// Every text column of the 2 tables in one string, to look for a token in.
async fn everything_stored(db: &Db) -> Result<String> {
    let pending = "SELECT challenge || state || device_key || COALESCE(sealed, '') FROM google_pending";
    let users = "SELECT subject || email || name || platform || app_version FROM google_users";
    let mut all = String::new();
    for text in [pending, users] {
        let rows: Vec<(String,)> = on_db!(db, text, text, |sql, pool| sqlx::query_as(sql)
            .fetch_all(pool)
            .await)?;
        all.extend(rows.into_iter().map(|(text,)| text));
    }
    Ok(all)
}

async fn users(db: &Db) -> Result<Vec<(String, String, String, i32)>> {
    let both = "SELECT email, platform, app_version, linked_accounts FROM google_users ORDER BY email";
    Ok(on_db!(db, both, both, |sql, pool| sqlx::query_as(sql)
        .fetch_all(pool)
        .await)?)
}

/// The Google access routes on `db`, with the stand in for Google behind
/// them.
async fn routes(db: &Db, received: Received) -> Result<Router> {
    let google = fake_google(received).await?;
    let mut config = GoogleAccessConfig::new("Test App", "https://app.example.com", "id", "the-secret")
        .main_scopes([CALENDAR, APPDATA])
        .linked_scopes([CALENDAR]);
    config.token_url = format!("{google}/token");
    config.revoke_url = format!("{google}/revoke");
    Ok(google_access_routes(GoogleAccessState::new(db.clone(), config)))
}

async fn sqlite() -> Result<Db> {
    let path = temp_dir().join(format!("hilen-google-test-{}.db", new_token()?));
    let pool = build_sqlite(&format!("sqlite://{}", path.display())).await?;
    migrate(&pool).await?;
    Ok(Db::from(&pool))
}

/// What the app of a sign in holds once the user is through the pages of
/// Google, and the code the server sent back to it.
struct Started {
    device:    DeviceKey,
    verifier:  String,
    challenge: String,
    code:      String,
}

/// The start page and the pages of Google, for an app that listens on
/// `PORT`. The last page of the server sends the browser there with the
/// code, only the app on that port gets it.
async fn through_google(app: &Router, role: &str) -> Result<Started> {
    // The real device code of the engine opens what this server seals.
    let device = DeviceKey::new()?;
    let key = device.public();
    let verifier = new_token()?;
    let challenge = hex::encode(Sha256::digest(verifier.as_bytes()));

    let response = get(
        app,
        &format!(
            "/google/start?challenge={challenge}&key={key}&role={role}&platform=macos&version=0.1.0&port={PORT}"
        ),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let state = query_value(&location(&response)?, "state")?;

    assert_eq!(poll(app, &verifier, &new_token()?).await?.status, "pending");

    // Google sends the browser back with a code, and the server sends it on
    // to the app.
    let response = get(app, &format!("/google/callback?code=code-{role}&state={state}")).await?;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let back = location(&response)?;
    assert_eq!(
        (back.scheme(), back.host_str(), back.port(), back.path()),
        ("http", Some("127.0.0.1"), Some(PORT), "/")
    );
    let code = query_value(&back, "code")?;

    Ok(Started {
        device,
        verifier,
        challenge,
        code,
    })
}

/// One sign in from the start page to the opened tokens.
async fn sign_in(app: &Router, db: &Db, role: &str) -> Result<Granted> {
    let started = through_google(app, role).await?;

    // What waits for the app is in the database, and no token and no code
    // can be read there.
    let stored = everything_stored(db).await?;
    assert!(!stored.contains("access-1"), "an access token is stored");
    assert!(!stored.contains("refresh-1"), "a refresh token is stored");
    assert!(!stored.contains(&started.code), "the code is stored");

    let done = poll(app, &started.verifier, &started.code).await?;
    assert_eq!(done.status, "done");
    let sealed = done.sealed.context("a finished poll has no sealed text")?;
    let granted: Granted = from_slice(&started.device.open(&started.challenge, &sealed)?)?;
    assert!(started.device.open("another challenge", &sealed).is_err());
    assert!(DeviceKey::new()?.open(&started.challenge, &sealed).is_err());

    // The hand over happens once.
    assert_eq!(
        poll(app, &started.verifier, &started.code).await?.status,
        "pending"
    );

    Ok(granted)
}

async fn the_whole_flow(db: Db) -> Result<()> {
    let received = Received::default();
    let app = routes(&db, received.clone()).await?;

    // The main account signs in and is counted.
    let main = sign_in(&app, &db, "main").await?;
    assert_eq!(main.access_token, "access-1-sub-main");
    assert_eq!(main.refresh_token, "refresh-1-sub-main");
    assert_eq!(
        (main.subject.as_str(), main.email.as_str()),
        ("sub-main", "ana@example.com")
    );
    assert_eq!(
        users(&db).await?,
        [(
            "ana@example.com".to_owned(),
            "macos".to_owned(),
            "0.1.0".to_owned(),
            0
        )]
    );

    // A linked account signs in and leaves no trace.
    let linked = sign_in(&app, &db, "linked").await?;
    assert_eq!(linked.refresh_token, "refresh-1-sub-linked");
    assert_eq!(users(&db).await?.len(), 1);
    assert!(!everything_stored(&db).await?.contains("work@example.com"));

    // The code went to Google with the secret, the app never had it.
    let exchange = received.lock().expect("the test lock")[0].clone();
    assert!(exchange.contains("client_secret=the-secret"));
    assert!(exchange.contains("grant_type=authorization_code"));

    // The main account renews its token and says how many accounts it has.
    let response = app
        .clone()
        .oneshot(post_json(
            "/google/refresh",
            &json!({
                "refresh_token": main.refresh_token,
                "linked_accounts": 2,
                "platform": "ios",
                "version": "0.2.0",
            }),
        )?)
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let renewed: serde_json::Value = from_slice(&body_of(response).await?)?;
    assert_eq!(
        renewed,
        json!({ "access_token": "access-2-sub-main", "expires_in": 3599 })
    );
    assert_eq!(
        users(&db).await?,
        [(
            "ana@example.com".to_owned(),
            "ios".to_owned(),
            "0.2.0".to_owned(),
            2
        )]
    );

    // A linked account renews too, and still leaves no trace.
    let response = app
        .clone()
        .oneshot(post_json(
            "/google/refresh",
            &json!({ "refresh_token": linked.refresh_token }),
        )?)
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(users(&db).await?.len(), 1);

    // A token Google no longer takes sends the app back to the sign in.
    let response = app
        .clone()
        .oneshot(post_json(
            "/google/refresh",
            &json!({ "refresh_token": "revoked" }),
        )?)
        .await?;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // A revoke goes on to Google, and a token Google forgot is fine too.
    for token in [linked.refresh_token.as_str(), "unknown"] {
        let response = app
            .clone()
            .oneshot(post_json("/google/revoke", &json!({ "token": token }))?)
            .await?;
        assert_eq!(response.status(), StatusCode::OK);
    }
    assert!(
        received
            .lock()
            .expect("the test lock")
            .contains(&"token=refresh-1-sub-linked".to_owned())
    );

    let stored = everything_stored(&db).await?;
    assert!(!stored.contains("refresh-1") && !stored.contains("access-"));
    Ok(())
}

#[tokio::test]
async fn sqlite_tokens_pass_through_and_nothing_readable_is_stored() -> Result<()> {
    the_whole_flow(sqlite().await?).await
}

#[tokio::test]
#[ignore = "needs HILEN_TEST_POSTGRES_URL"]
async fn postgres_tokens_pass_through_and_nothing_readable_is_stored() -> Result<()> {
    on_empty_postgres(async |pool: PgPool| {
        migrate(&pool).await?;
        the_whole_flow(Db::from(&pool)).await
    })
    .await
}

// The failure this prevents: a person makes a start link with a verifier
// and a key of their own, sends it to somebody, and polls the tokens of
// that somebody with the verifier alone once they sign in.
#[tokio::test]
async fn a_poll_with_the_verifier_alone_gets_no_tokens() -> Result<()> {
    let app = routes(&sqlite().await?, Received::default()).await?;
    let started = through_google(&app, "main").await?;

    let response = app
        .clone()
        .oneshot(post_json(
            "/google/poll",
            &json!({ "verifier": started.verifier }),
        )?)
        .await?;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = String::from_utf8(body_of(response).await?)?;
    assert!(!body.contains("sealed"), "{body}");

    for guess in [String::new(), new_token()?] {
        assert_eq!(poll(&app, &started.verifier, &guess).await?.status, "pending");
    }

    // The sign in still waits for the app that has the code.
    assert_eq!(poll(&app, &started.verifier, &started.code).await?.status, "done");
    Ok(())
}

#[tokio::test]
async fn a_poll_with_the_verifier_and_the_code_gets_the_tokens() -> Result<()> {
    let app = routes(&sqlite().await?, Received::default()).await?;
    let started = through_google(&app, "main").await?;

    let done = poll(&app, &started.verifier, &started.code).await?;
    assert_eq!(done.status, "done");
    let sealed = done.sealed.context("a finished poll has no sealed text")?;
    let granted: Granted = from_slice(&started.device.open(&started.challenge, &sealed)?)?;
    assert_eq!(granted.refresh_token, "refresh-1-sub-main");
    Ok(())
}

#[tokio::test]
async fn a_code_works_only_once() -> Result<()> {
    let app = routes(&sqlite().await?, Received::default()).await?;
    let first = through_google(&app, "main").await?;
    let second = through_google(&app, "linked").await?;

    assert_eq!(poll(&app, &first.verifier, &first.code).await?.status, "done");
    assert_eq!(poll(&app, &first.verifier, &first.code).await?.status, "pending");

    // A code goes with its own sign in only.
    assert_eq!(poll(&app, &second.verifier, &first.code).await?.status, "pending");
    assert_eq!(poll(&app, &second.verifier, &second.code).await?.status, "done");
    Ok(())
}

/// A page of this server reads its code from the storage of its origin, a
/// native app sends the browser on to the last page.
#[tokio::test]
async fn a_page_reads_its_code_from_the_storage_of_its_origin() -> Result<()> {
    let app = routes(&sqlite().await?, Received::default()).await?;
    let device = DeviceKey::new()?;
    let verifier = new_token()?;
    let challenge = hex::encode(Sha256::digest(verifier.as_bytes()));

    let response = get(
        &app,
        &format!(
            "/google/start?challenge={challenge}&key={}&role=main&page=1",
            device.public()
        ),
    )
    .await?;
    let state = query_value(&location(&response)?, "state")?;

    let response = get(&app, &format!("/google/callback?code=code-main&state={state}")).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let html = String::from_utf8(body_of(response).await?)?;
    let write = format!(
        r#"localStorage.setItem("{}", ""#,
        HandBack::storage_key(&challenge)
    );
    let at = html.find(&write).context("the page writes no code")? + write.len();
    let code = html.get(at..at + 64).context("the code is cut")?;

    assert_eq!(poll(&app, &verifier, code).await?.status, "done");

    let html = String::from_utf8(body_of(get(&app, "/google/done").await?).await?)?;
    assert!(html.contains("You are signed in to Test App"), "{html}");
    Ok(())
}

#[tokio::test]
async fn a_start_with_a_bad_key_challenge_or_way_back_is_refused() -> Result<()> {
    let app = routes(&sqlite().await?, Received::default()).await?;

    let challenge = "a1".repeat(32);
    let key = DeviceKey::new()?.public();
    for uri in [
        format!("/google/start?challenge={challenge}&key=short&role=main&port={PORT}"),
        format!(
            "/google/start?challenge=nothex&key={}&role=main&port={PORT}",
            "A".repeat(43)
        ),
        // A link with no way back, or with 2 of them.
        format!("/google/start?challenge={challenge}&key={key}&role=main"),
        format!("/google/start?challenge={challenge}&key={key}&role=main&port={PORT}&page=1"),
        format!("/google/start?challenge={challenge}&key={key}&role=main&port=0"),
    ] {
        let response = get(&app, &uri).await?;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{uri}");
    }
    Ok(())
}
