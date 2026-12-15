//! Puts the hilen GNOME Shell extension into the extension folder of the
//! user and turns it on. GNOME Shell looks for new extensions only when it
//! starts, so a first install works from the next login on.

use std::{
    collections::HashMap,
    fs::{create_dir_all, metadata, read, write},
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use futures_util::{Stream, StreamExt};
use log::{debug, info, warn};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::process::Command;
use zbus::{Connection, fdo::DBusProxy, names::BusName, proxy, zvariant::OwnedValue};

use crate::{gm::LossyConvert, window::Window};

const UUID: &str = "hilen-tray@hilen.github.io";
/// Built from `ts/` by `make gnome-tray`, see `docs/tray.md`.
const FILES: [(&str, &str); 2] = [
    ("metadata.json", include_str!("ts/extension/metadata.json")),
    ("extension.js", include_str!("ts/extension/extension.js")),
];

#[proxy(
    interface = "org.gnome.Shell.Extensions",
    default_service = "org.gnome.Shell",
    default_path = "/org/gnome/Shell",
    gen_blocking = false
)]
trait ShellExtensions {
    fn get_extension_info(&self, uuid: &str) -> zbus::Result<HashMap<String, OwnedValue>>;

    fn enable_extension(&self, uuid: &str) -> zbus::Result<bool>;

    #[zbus(signal)]
    fn extension_state_changed(&self, uuid: &str, state: HashMap<String, OwnedValue>) -> zbus::Result<()>;
}

/// `ExtensionState` of `js/misc/extensionUtils.js` in GNOME Shell 45 and 46.
/// An extension that is turned on passes `INACTIVE` at every login on its way
/// to `ACTIVE`.
const ACTIVE: u32 = 1;
const ERROR: u32 = 3;
const OUT_OF_DATE: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Extension {
    /// Turned off by the user, or GNOME did not turn it on.
    Absent,
    /// The running shell has not seen the files, it loads them at the next
    /// login.
    NextLogin,
    /// Turned on, and the shell has not brought it up yet, like at login.
    Loading,
    On,
    /// Just turned on, it comes up in a moment.
    TurnedOn,
    /// GNOME cannot run it, like an error in its code.
    Failed,
}

pub(super) async fn ensure(connection: &Connection) -> Result<Extension> {
    if Window::headless() {
        return Ok(Extension::Absent);
    }
    let wrote = write_files()?;

    let shell = ShellExtensionsProxy::new(connection).await?;
    let info = shell.get_extension_info(UUID).await?;
    if info.is_empty() {
        // At login the shell answers before it looked for its extensions.
        if wrote || files_newer_than_shell(connection).await? {
            info!("GNOME Shell loads the hilen tray extension from the next login on");
            return Ok(Extension::NextLogin);
        }
        info!("GNOME Shell has not loaded the hilen tray extension yet");
        return Ok(Extension::Loading);
    }
    if enabled(&info) {
        return Ok(match state(&info) {
            Some(ACTIVE) => Extension::On,
            Some(ERROR | OUT_OF_DATE) => {
                warn!(
                    "GNOME Shell cannot run the hilen tray extension: {:?}",
                    info.get("error")
                );
                Extension::Failed
            }
            other => {
                info!(
                    "The hilen tray extension is turned on and in state {other:?}, GNOME Shell brings it up"
                );
                Extension::Loading
            }
        });
    }
    if turned_off_by_user().await? {
        info!("The hilen tray extension is turned off in GNOME, the tray uses an AppIndicator icon");
        return Ok(Extension::Absent);
    }
    if shell.enable_extension(UUID).await? {
        info!("Turned the hilen tray extension on");
        Ok(Extension::TurnedOn)
    } else {
        Ok(Extension::Absent)
    }
}

/// A change of the extension in GNOME Shell that ends a wait for it: GNOME
/// cannot run it, or the user turned it off.
pub(super) async fn give_ups(connection: &Connection) -> Result<impl Stream<Item = String> + Unpin> {
    let changes = ShellExtensionsProxy::new(connection)
        .await?
        .receive_extension_state_changed_with_args(&[(0, UUID)])
        .await?;
    Ok(changes
        .filter_map(|change| async move {
            let args = change.args().ok()?;
            let info = args.state();
            match state(info) {
                Some(ERROR | OUT_OF_DATE) => {
                    Some(format!("GNOME Shell cannot run it: {:?}", info.get("error")))
                }
                _ if !enabled(info) => Some("the user turned it off".to_string()),
                _ => None,
            }
        })
        .boxed())
}

fn enabled(info: &HashMap<String, OwnedValue>) -> bool {
    info.get("enabled")
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false)
}

/// GNOME Shell sends the state as a double.
fn state(info: &HashMap<String, OwnedValue>) -> Option<u32> {
    let state = info.get("state").and_then(|value| f64::try_from(value).ok())?;
    Some(state.lossy_convert())
}

fn dir() -> Result<PathBuf> {
    Ok(dirs::data_dir()
        .context("no data folder")?
        .join("gnome-shell/extensions")
        .join(UUID))
}

/// Writes the files that differ and tells whether it wrote any.
fn write_files() -> Result<bool> {
    let dir = dir()?;
    create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let mut wrote = false;
    for (name, text) in FILES {
        let path = dir.join(name);
        if read(&path).is_ok_and(|old| old == text.as_bytes()) {
            continue;
        }
        write(&path, text).with_context(|| format!("write {}", path.display()))?;
        info!("Wrote {}", path.display());
        wrote = true;
    }
    debug!("The hilen tray extension is in {}", dir.display());
    Ok(wrote)
}

/// The files changed after GNOME Shell started, which looks for extensions
/// only at its start.
async fn files_newer_than_shell(connection: &Connection) -> Result<bool> {
    let shell = BusName::try_from("org.gnome.Shell")?;
    let pid = DBusProxy::new(connection).await?.get_connection_unix_process_id(shell).await?;
    let pid = Pid::from_u32(pid);
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        false,
        ProcessRefreshKind::nothing(),
    );
    let started =
        UNIX_EPOCH + Duration::from_secs(system.process(pid).context("no GNOME Shell process")?.start_time());
    let path = dir()?.join(FILES[1].0);
    let changed = metadata(&path)
        .and_then(|metadata| metadata.modified())
        .with_context(|| format!("the time of {}", path.display()))?;
    debug!(
        "GNOME Shell started at {started:?}, {} changed at {changed:?}",
        path.display()
    );
    Ok(changed > started)
}

/// The Extensions app keeps an extension the user turned off in this list,
/// and the engine never turns such an extension on again.
async fn turned_off_by_user() -> Result<bool> {
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.shell", "disabled-extensions"])
        .output()
        .await
        .context("gsettings")?;
    ensure!(
        output.status.success(),
        "gsettings failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8_lossy(&output.stdout).contains(&format!("'{UUID}'")))
}
