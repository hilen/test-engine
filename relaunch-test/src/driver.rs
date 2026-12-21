//! Run from a terminal on a Mac with the path of the update, the build with
//! the `update` feature:
//!
//! ```sh
//! relaunch-test <update build> [--control]
//! ```
//!
//! It puts this binary into a bundle in the temp folder, signs the bundle and
//! the update, serves a manifest with a higher version on localhost, writes
//! the settings of the copies next to the bundle and starts the bundle with
//! `open`, like a double click. Then it reads the report of the
//! copies and the system log of runningboard and Local Network privacy.
//! `--control` makes the first copy start the update with a plain spawn, the
//! run must then show the bug. A run over ssh shows nothing, macOS lets every
//! program started over ssh reach the local network.

use std::{
    collections::BTreeMap,
    env::{args, current_exe, temp_dir, var},
    fs::{File, copy, create_dir_all, read, read_to_string, remove_dir_all, write},
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    process::{Command, id},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::sleep,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use axum::{Router, http::StatusCode, routing::get};
use ed25519_dalek::{Signer, SigningKey};
use hilen::{
    chrono::{DateTime, Local, TimeDelta},
    project_name,
    updater::{UpdateArtifact, UpdateManifest, platform_key},
};
use sha2::{Digest, Sha256};
use tokio::{net::TcpListener, runtime::Runtime};

use crate::{
    app::{BUILD, CONTROL, FIRST, KEY, UPDATE},
    probe::{APP, CHILD, DONE, PATIENCE, REPORT, ROLE, SETTINGS, TARGET},
};

const USAGE: &str = "usage: relaunch-test <update build> [--control]";
const NAME: &str = "relaunch-test";
const BUNDLE_ID: &str = "vladas.test-engine.relaunch-test";
/// A codesign identity for the bundle and the update, `-` signs ad hoc.
const IDENTITY: &str = "RELAUNCH_TEST_IDENTITY";
/// Higher than the version of any build of the workspace.
const NEWER: &str = "99.0.0";
/// The router of the home network, it takes a connection on its web port.
const DEFAULT_TARGET: &str = "192.168.0.1:80";
/// The time for the Local Network question in the run that must reach.
const PATIENCE_TO_REACH: u64 = 120;
const PATIENCE_TO_FAIL: u64 = 15;
const WAIT_EXTRA: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(500);
/// The system log has a line a moment after it happened.
const LOG_DELAY: Duration = Duration::from_secs(3);
const OPEN: &str = "/usr/bin/open";
const CODESIGN: &str = "/usr/bin/codesign";
const LOG: &str = "/usr/bin/log";
const LOG_PREDICATE: &str =
    r#"process == "runningboardd" OR process == "UserEventAgent" OR process == "nehelper""#;
const BLOCKED: &str = "local network blocked notification";

pub(crate) fn drive() -> Result<()> {
    ensure!(
        BUILD == FIRST,
        "this is the update build, run the first build with this one as its argument"
    );
    let mut args = args().skip(1);
    let update = PathBuf::from(args.next().context(USAGE)?);
    let control = match args.next().as_deref() {
        None => false,
        Some("--control") => true,
        Some(other) => bail!("unknown argument {other}, {USAGE}"),
    };
    let target = var(TARGET).unwrap_or_else(|_| DEFAULT_TARGET.to_string());
    let patience = if control {
        PATIENCE_TO_FAIL
    } else {
        PATIENCE_TO_REACH
    };

    let dir = temp_dir().join(format!("{NAME}-{}", id()));
    let app = make_bundle(&dir)?;
    let served = dir.join(NAME);
    copy(&update, &served).with_context(|| format!("failed to copy {}", update.display()))?;
    sign(&app)?;
    sign(&served)?;
    let binary = read(&served)?;
    let key = SigningKey::from_bytes(&seed()?);

    let runtime = Runtime::new()?;
    let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0"))?;
    let port = listener.local_addr()?.port();
    let manifest = manifest(&binary, &key, port)?;
    runtime.spawn(serve(listener, manifest, binary));

    let report = dir.join("report");
    let start = Local::now() - TimeDelta::seconds(1);
    let url_env = format!("{}_UPDATE_URL", project_name!().to_uppercase().replace('-', "_"));
    let mut settings = BTreeMap::from([
        ("HILEN_HEADLESS".to_string(), "1".to_string()),
        (
            "HILEN_DATA_DIR".to_string(),
            dir.join("data").display().to_string(),
        ),
        (url_env, format!("http://127.0.0.1:{port}/updater.json")),
        (KEY.to_string(), hex::encode(key.verifying_key().to_bytes())),
        (ROLE.to_string(), APP.to_string()),
        (REPORT.to_string(), report.display().to_string()),
        (TARGET.to_string(), target),
        (PATIENCE.to_string(), patience.to_string()),
    ]);
    if control {
        settings.insert(CONTROL.to_string(), "1".to_string());
    }
    write(dir.join(SETTINGS), serde_json::to_vec(&settings)?)?;
    // An empty env, as the engine starts the update, keeps the env of this
    // shell out of the copies and out of the system log.
    run(Command::new(OPEN).env_clear().arg("-n").arg(&app))?;

    let lines = wait_for_done(&report, Duration::from_secs(2 * patience) + WAIT_EXTRA)?;
    sleep(LOG_DELAY);
    let log = system_log(&start)?;
    let result = judge(&lines, &log, control);
    match &result {
        Ok(()) => remove_dir_all(&dir)?,
        Err(_) => println!("kept {} for a look", dir.display()),
    }
    result
}

fn make_bundle(dir: &Path) -> Result<PathBuf> {
    let app = dir.join("RelaunchTest.app");
    let contents = app.join("Contents");
    let folder = contents.join("MacOS");
    create_dir_all(&folder)?;
    copy(current_exe()?, folder.join(NAME))?;
    write(contents.join("Info.plist"), info_plist())?;
    Ok(app)
}

fn info_plist() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>RelaunchTest</string>
  <key>CFBundleIdentifier</key><string>{BUNDLE_ID}</string>
  <key>CFBundleExecutable</key><string>{NAME}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>LSUIElement</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>The relaunch test of test-engine connects to a host on the local network.</string>
</dict>
</plist>
"#
    )
}

fn sign(path: &Path) -> Result<()> {
    let identity = var(IDENTITY).unwrap_or_else(|_| "-".to_string());
    run(Command::new(CODESIGN).args(["--force", "--sign", &identity]).arg(path))
}

fn seed() -> Result<[u8; 32]> {
    let mut seed = [0; 32];
    File::open("/dev/urandom")?.read_exact(&mut seed)?;
    Ok(seed)
}

fn manifest(binary: &[u8], key: &SigningKey, port: u16) -> Result<Vec<u8>> {
    let artifact = UpdateArtifact {
        url:    format!("http://127.0.0.1:{port}/{NAME}"),
        size:   u64::try_from(binary.len())?,
        sha256: hex::encode(Sha256::digest(binary)),
        sig:    hex::encode(key.sign(binary).to_bytes()),
    };
    let manifest = UpdateManifest {
        version:   NEWER.to_string(),
        notes:     String::new(),
        platforms: [(platform_key(), artifact)].into(),
    };
    Ok(serde_json::to_vec(&manifest)?)
}

/// The manifest is gone once the update was downloaded, so the new copy finds
/// no update and does not install it again.
async fn serve(listener: TcpListener, manifest: Vec<u8>, binary: Vec<u8>) {
    let downloaded = Arc::new(AtomicBool::new(false));
    let gone = downloaded.clone();
    let router = Router::new()
        .route(
            "/updater.json",
            get(move || {
                let manifest = manifest.clone();
                let gone = gone.load(Ordering::Relaxed);
                async move {
                    println!("serve: the manifest, {}", if gone { "gone" } else { "sent" });
                    if gone {
                        Err(StatusCode::NOT_FOUND)
                    } else {
                        Ok(manifest)
                    }
                }
            }),
        )
        .route(
            &format!("/{NAME}"),
            get(move || {
                let binary = binary.clone();
                downloaded.store(true, Ordering::Relaxed);
                async move {
                    println!("serve: the update, {} bytes", binary.len());
                    binary
                }
            }),
        );
    if let Err(err) = axum::serve(listener, router).await {
        println!("serve: stopped, {err}");
    }
}

fn run(command: &mut Command) -> Result<()> {
    let output = command.output()?;
    ensure!(
        output.status.success(),
        "{command:?} failed with {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}

fn wait_for_done(report: &Path, wait: Duration) -> Result<Vec<String>> {
    let start = Instant::now();
    let mut shown = 0;
    loop {
        let lines: Vec<String> = match read_to_string(report) {
            Ok(text) => text.lines().map(str::to_string).collect(),
            Err(err) if err.kind() == ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(err).with_context(|| format!("failed to read {}", report.display())),
        };
        for line in lines.iter().skip(shown) {
            println!("report: {line}");
        }
        shown = lines.len();
        if lines.iter().any(|line| line == DONE) {
            return Ok(lines);
        }
        ensure!(
            start.elapsed() < wait,
            "no {DONE} line in {} after {} s",
            report.display(),
            wait.as_secs()
        );
        sleep(POLL);
    }
}

fn system_log(start: &DateTime<Local>) -> Result<String> {
    let start = start.format("%Y-%m-%d %H:%M:%S").to_string();
    let output = Command::new(LOG)
        .args([
            "show",
            "--info",
            "--style",
            "compact",
            "--start",
            &start,
            "--predicate",
            LOG_PREDICATE,
        ])
        .output()?;
    ensure!(
        output.status.success(),
        "log show failed with {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn judge(lines: &[String], log: &str, control: bool) -> Result<()> {
    let first = field_of(lines, FIRST, "pid")?;
    let update = field_of(lines, UPDATE, "pid")?;
    let child = field_of(lines, CHILD, "pid")?;
    // The child reads it while the update waits for the child, so it is no
    // answer of an exited process.
    let child_responsible = field_of(lines, CHILD, "responsible")?;

    println!();
    for (role, pid) in [(FIRST, &first), (UPDATE, &update), (CHILD, &child)] {
        let tracked = tracked_as(log, pid).unwrap_or_else(|| "nothing".to_string());
        println!("{role:<7} pid {pid:<6} runningboard tracks it as {tracked}");
    }
    let privacy: Vec<&str> = log
        .lines()
        .filter(|line| !line.contains("runningboardd"))
        .filter(|line| [&first, &update, &child].iter().any(|pid| names_pid(line, pid)))
        .collect();
    println!("Local Network lines that name 1 of the 3 pids: {}", privacy.len());
    for line in &privacy {
        println!("  {line}");
    }

    let own_app = tracked_as(log, &update)
        .is_some_and(|name| name.starts_with(&format!("app<application.{BUNDLE_ID}")));
    let reached = reached(lines, UPDATE) && reached(lines, CHILD);
    let blocked_by_first = privacy
        .iter()
        .any(|line| line.contains(BLOCKED) && names_pid(line, &format!("pid: {first}")));
    let child_of_update = child_responsible == update;
    println!(
        "update is its own app: {own_app}, update and child reached the local network: {reached}, blocked notification names the first copy: {blocked_by_first}, macOS holds the update responsible for the child: {child_of_update}"
    );

    if control {
        ensure!(
            !own_app && !reached && blocked_by_first,
            "the plain spawn did not show the bug, the test cannot tell the fix from the bug"
        );
        println!("PASS: the plain spawn shows the bug");
    } else {
        ensure!(
            own_app && reached && child_of_update && !blocked_by_first,
            "the update did not start as its own app"
        );
        println!("PASS: the update is its own app and reaches the local network with its child");
    }
    Ok(())
}

fn field_of(lines: &[String], role: &str, key: &str) -> Result<String> {
    let prefix = format!("role={role} ");
    let key = format!("{key}=");
    lines
        .iter()
        .filter(|line| line.starts_with(&prefix))
        .find_map(|line| line.split_whitespace().find_map(|word| word.strip_prefix(&key)))
        .map(str::to_string)
        .with_context(|| format!("the report has no {key} of {role}"))
}

fn reached(lines: &[String], role: &str) -> bool {
    let prefix = format!("role={role} ");
    lines.iter().any(|line| line.starts_with(&prefix) && line.contains(" reached "))
}

/// The name runningboard gives the process, like `app<application.<bundle
/// id>...>` for an app that launchd started and `anon<name>` for another.
fn tracked_as(log: &str, pid: &str) -> Option<String> {
    let end = format!(":{pid}]");
    log.lines().filter(|line| line.contains("runningboardd")).find_map(|line| {
        let stop = line.find(&end)?;
        let begin = line[..stop].rfind('[')? + 1;
        Some(line[begin..stop].to_string())
    })
}

fn names_pid(line: &str, pid: &str) -> bool {
    line.match_indices(pid).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + pid.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_digit()) && !after.is_some_and(|c| c.is_ascii_digit())
    })
}
