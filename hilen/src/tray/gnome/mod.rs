//! The tray of GNOME through the hilen GNOME Shell extension in `ts/`, see
//! the GNOME section of `docs/tray.md`. The `AppIndicator` extension of GNOME
//! opens a panel only on a double click and leaves it where GNOME puts a
//! window, so the hilen extension shows the icon itself, reports every
//! click, moves the panel next to the icon and keeps the windows of a tray
//! app out of the window list.

mod install;

use std::{
    env::{args_os, current_dir, current_exe, var, var_os, vars_os},
    io::Cursor,
    pin::pin,
    process::{Command, exit},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use futures_util::StreamExt;
use install::Extension;
use log::{debug, info, warn};
use tokio::{
    select,
    sync::{mpsc, oneshot},
    time::sleep,
};
use zbus::{Connection, fdo::DBusProxy, proxy, proxy::CacheProperties};

use super::{TrayClick, clicked, linux::Glyph, place::to_points, sni::Sni};
use crate::{
    deps::hreads::{on_main, unasync},
    gm::{
        LossyConvert,
        flat::{Point, Rect},
    },
    window::Display,
};

const BUS_NAME: &str = "io.github.hilen.Tray";
/// The `VERSION` of `ts/extension/extension.ts`. A version only adds methods,
/// so the engine also uses an extension of another version, like the one an
/// older engine wrote, which runs until the next login.
const VERSION: u32 = 2;
/// The first version with `SetIcon`.
const SET_ICON_VERSION: u32 = 2;
/// `child` in a process the extension started, `off` turns the extension
/// off for this process.
const HOST_ENV: &str = "HILEN_TRAY_HOST";
const CHILD: &str = "child";
/// At login GNOME Shell turns its extensions on one after another. On a laptop
/// with GNOME 46 the hilen one is up within 8 s of the app.
const HAND_OFF_WAIT: Duration = Duration::from_secs(30);
/// An extension just turned on comes up within a moment.
const TURNED_ON_WAIT: Duration = Duration::from_secs(2);

#[proxy(
    interface = "io.github.hilen.Tray",
    default_service = "io.github.hilen.Tray",
    default_path = "/io/github/hilen/Tray",
    gen_blocking = false
)]
trait Host {
    #[zbus(property)]
    fn version(&self) -> zbus::Result<u32>;

    fn add_icon(&self, id: &str, png: &[u8], name: &str) -> zbus::Result<()>;

    fn remove_icon(&self, id: &str) -> zbus::Result<()>;

    fn set_icon(&self, id: &str, png: &[u8]) -> zbus::Result<()>;

    fn launch(&self, argv: &[&str], cwd: &str, env: &[&str]) -> zbus::Result<()>;

    #[zbus(signal)]
    fn clicked(&self, id: &str, x: i32, y: i32, width: i32, height: i32) -> zbus::Result<()>;
}

/// The session runs GNOME and the user did not turn the extension off for
/// this process.
pub(super) fn wanted() -> bool {
    if var(HOST_ENV).is_ok_and(|value| value == "off") {
        return false;
    }
    var("XDG_CURRENT_DESKTOP").is_ok_and(|desktops| desktops.split(':').any(|desktop| desktop == "GNOME"))
}

/// A tray app on GNOME under Wayland asks the extension to start it again
/// as a client of its own and ends, since only the windows of such a client
/// can leave the window list. Returns when this process goes on.
pub(crate) fn hand_off() {
    if var(HOST_ENV).is_ok_and(|value| value == CHILD) {
        info!("The hilen tray extension started this process");
        return;
    }
    if !wanted() || var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    match unasync(launch_through_host()) {
        Ok(true) => {
            info!("The hilen tray extension starts this app again as its own, this process ends");
            log::logger().flush();
            exit(0);
        }
        Ok(false) => info!("The app starts on its own, the hilen tray extension does not start it again"),
        Err(err) => warn!("The hilen tray extension did not start this app, it runs on its own: {err:#}"),
    }
}

/// A copy of the app that this process starts, like the new binary of a
/// self update, is no client of the extension. Without the mark it hands
/// off again. A mark of `off` stays.
pub(crate) fn drop_child_mark(command: &mut Command) {
    drop_mark(command, var(HOST_ENV).ok().as_deref());
}

fn drop_mark(command: &mut Command, host: Option<&str>) {
    if host == Some(CHILD) {
        command.env_remove(HOST_ENV);
    }
}

async fn launch_through_host() -> Result<bool> {
    let connection = Connection::session().await?;
    let extension = install::ensure(&connection).await?;
    let host = HostProxy::builder(&connection)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    if wait_for_host(&connection, &host, extension, HAND_OFF_WAIT).await?.is_none() {
        return Ok(false);
    }

    let exe = current_exe().context("current exe")?;
    let mut argv = vec![exe.to_str().context("the exe path is not UTF-8")?.to_string()];
    for arg in args_os().skip(1) {
        argv.push(
            arg.into_string()
                .map_err(|arg| anyhow!("the argument {} is not UTF-8", arg.display()))?,
        );
    }
    let cwd = current_dir().context("current dir")?;
    let cwd = cwd.to_str().context("the current dir is not UTF-8")?;
    let mut env = Vec::new();
    for (key, value) in vars_os() {
        match (key.into_string(), value.into_string()) {
            (Ok(key), Ok(value)) if key != HOST_ENV => env.push(format!("{key}={value}")),
            (Ok(_), Ok(_)) => {}
            (key, _) => warn!("The env var {key:?} is not UTF-8, the started app goes without it"),
        }
    }
    env.push(format!("{HOST_ENV}={CHILD}"));

    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    let env: Vec<&str> = env.iter().map(String::as_str).collect();
    host.launch(&argv, cwd, &env).await?;
    Ok(true)
}

/// The version of the extension once it runs. Waits up to `limit` for it to
/// come up, and stops at once when GNOME cannot run it or the user turns it
/// off.
async fn wait_for_host(
    connection: &Connection,
    host: &HostProxy<'_>,
    extension: Extension,
    limit: Duration,
) -> Result<Option<u32>> {
    match extension {
        Extension::Absent | Extension::NextLogin | Extension::Failed => return Ok(None),
        Extension::Loading | Extension::On | Extension::TurnedOn => {}
    }
    let dbus = DBusProxy::new(connection).await?;
    let mut owners = dbus.receive_name_owner_changed_with_args(&[(0, BUS_NAME)]).await?;
    let mut give_ups = install::give_ups(connection).await?;
    if dbus.name_has_owner(BUS_NAME.try_into()?).await? {
        return running_version(host).await.map(Some);
    }
    if limit.is_zero() {
        debug!("The hilen tray extension is not on D-Bus");
        return Ok(None);
    }
    info!("Waiting up to {limit:?} for the hilen tray extension");
    let started = Instant::now();
    let mut deadline = pin!(sleep(limit));
    loop {
        select! {
            Some(change) = owners.next() => {
                if change.args()?.new_owner().is_some() {
                    info!("The hilen tray extension came up after {:?}", started.elapsed());
                    return running_version(host).await.map(Some);
                }
            }
            Some(why) = give_ups.next() => {
                info!("The wait for the hilen tray extension ends, {why}");
                return Ok(None);
            }
            () = &mut deadline => {
                warn!("The hilen tray extension did not come up within {limit:?}");
                return Ok(None);
            }
        }
    }
}

async fn running_version(host: &HostProxy<'_>) -> Result<u32> {
    let version = host.version().await?;
    if version != VERSION {
        info!(
            "The hilen tray extension runs in version {version}, this engine brings {VERSION}, GNOME Shell loads it at the next login"
        );
    }
    Ok(version)
}

/// Shows the icon `id` through the extension while it runs and through ksni
/// while it does not, until `stopped`. An error leaves the icon to the caller.
pub(super) async fn serve(
    id: u64,
    glyph: &mut Glyph,
    tooltip: &str,
    stopped: &mut oneshot::Receiver<()>,
    pictures: &mut mpsc::UnboundedReceiver<Glyph>,
) -> Result<()> {
    let connection = Connection::session().await?;
    let extension = install::ensure(&connection).await?;
    let host = HostProxy::builder(&connection)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let mut owners = host.inner().receive_owner_changed().await?;
    let mut clicks = host.receive_clicked().await?;
    let key = id.to_string();
    let mut png = png_of(glyph)?;

    let mut fallback = None;
    // The icon does not wait, it moves into the extension when it comes up.
    let limit = if extension == Extension::TurnedOn {
        TURNED_ON_WAIT
    } else {
        Duration::ZERO
    };
    // The version of the extension while the icon is in it.
    let mut on_host = wait_for_host(&connection, &host, extension, limit).await?;
    if on_host.is_some() {
        host.add_icon(&key, &png, tooltip).await?;
        info!("Tray icon {id} is in the hilen tray extension");
    } else {
        fallback = Some(Sni::new(id, glyph, tooltip)?);
    }

    loop {
        select! {
            _ = &mut *stopped => {
                if on_host.is_some() && let Err(err) = host.remove_icon(&key).await {
                    warn!("The hilen tray extension did not take tray icon {id} away: {err}");
                }
                return Ok(());
            }
            Some(owner) = owners.next() => {
                on_host = match owner {
                    Some(_) => Some(running_version(&host).await?),
                    None => None,
                };
                if on_host.is_some() {
                    host.add_icon(&key, &png, tooltip).await?;
                    fallback = None;
                    info!("Tray icon {id} moved to the hilen tray extension");
                } else if fallback.is_none() {
                    fallback = Some(Sni::new(id, glyph, tooltip)?);
                    info!("The hilen tray extension is gone, tray icon {id} is an AppIndicator icon");
                }
            }
            Some(new) = pictures.recv() => {
                *glyph = new;
                png = png_of(glyph)?;
                match on_host {
                    Some(version) if version >= SET_ICON_VERSION => host.set_icon(&key, &png).await?,
                    Some(version) => info!(
                        "The hilen tray extension runs in version {version} with no SetIcon, tray icon {id} keeps its picture until the next login"
                    ),
                    None => {
                        if let Some(sni) = &fallback {
                            sni.set_glyph(glyph)?;
                        }
                    }
                }
            }
            Some(click) = clicks.next() => {
                let args = click.args()?;
                if args.id == key {
                    let (x, y, width, height) = (args.x, args.y, args.width, args.height);
                    on_main(move || clicked(id, click_of(x, y, width, height)));
                }
            }
        }
    }
}

/// The icon in pixels of the shell, the same pixels a click of the
/// `AppIndicator` extension reports. On the main thread, for `Display::all`.
fn click_of(x: i32, y: i32, width: i32, height: i32) -> TrayClick {
    let displays = Display::all();
    let origin = to_points(Point::new(x.lossy_convert(), y.lossy_convert()), &displays);
    let far = to_points(
        Point::new((x + width).lossy_convert(), (y + height).lossy_convert()),
        &displays,
    );
    let icon = Rect::new(origin.x, origin.y, far.x - origin.x, far.y - origin.y);
    TrayClick {
        point: icon.center(),
        icon:  Some(icon),
    }
}

fn png_of(glyph: &Glyph) -> Result<Vec<u8>> {
    let image = image::RgbaImage::from_raw(glyph.width, glyph.height, glyph.pixels.clone())
        .context("the glyph has a wrong size")?;
    let mut png = Vec::new();
    image.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)?;
    Ok(png)
}

#[cfg(test)]
mod test {
    use std::{ffi::OsStr, process::Command};

    use super::{CHILD, HOST_ENV, drop_mark};

    fn dropped(command: &Command) -> bool {
        command
            .get_envs()
            .any(|(key, value)| key == OsStr::new(HOST_ENV) && value.is_none())
    }

    #[test]
    fn a_relaunched_child_hands_off_again() {
        let mut command = Command::new("app");
        drop_mark(&mut command, Some(CHILD));
        assert!(dropped(&command));
    }

    #[test]
    fn a_relaunch_keeps_the_extension_off() {
        let mut command = Command::new("app");
        drop_mark(&mut command, Some("off"));
        assert_eq!(command.get_envs().count(), 0);
    }

    #[test]
    fn a_relaunch_of_an_app_on_its_own_keeps_its_env() {
        let mut command = Command::new("app");
        drop_mark(&mut command, None);
        assert_eq!(command.get_envs().count(), 0);
    }
}
