//! The report lines every copy writes, and the connection to the local
//! network that the new copy and its child make.

use std::{
    collections::BTreeMap,
    env::{current_exe, set_var, var, var_os},
    ffi::OsStr,
    fs::{OpenOptions, read_to_string},
    io::{ErrorKind, Write},
    net::{SocketAddr, TcpStream},
    os::unix::process::parent_id,
    path::PathBuf,
    process::id,
    thread::sleep,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};

/// Which part of the test a process is. With none it drives the test.
pub(crate) const ROLE: &str = "RELAUNCH_TEST_ROLE";
pub(crate) const APP: &str = "app";
pub(crate) const CHILD: &str = "child";
/// The file every copy appends its lines to.
pub(crate) const REPORT: &str = "RELAUNCH_TEST_REPORT";
/// An `ip:port` on the local network that takes a TCP connection.
pub(crate) const TARGET: &str = "RELAUNCH_TEST_TARGET";
/// The last line, the new copy writes it after its child ended.
pub(crate) const DONE: &str = "done";
/// How many seconds a blocked connection is tried again. macOS may drop a
/// try before the user answers its Local Network question.
pub(crate) const PATIENCE: &str = "RELAUNCH_TEST_PATIENCE";

/// The env of the test, in the folder of the bundle. A copy that
/// `LaunchServices` starts gets the env of a double click, not the one of the
/// test.
pub(crate) const SETTINGS: &str = "relaunch-test.json";

const TRY_TIMEOUT: Duration = Duration::from_secs(3);
const PAUSE: Duration = Duration::from_secs(1);

unsafe extern "C" {
    /// A private call of libSystem. Once the responsible process has exited
    /// it answers `pid` itself, so a read is proof only while that one runs.
    fn responsibility_get_pid_responsible_for_pid(pid: i32) -> i32;
}

fn responsible_pid() -> Result<i32> {
    let pid = i32::try_from(id())?;
    // SAFETY: the call only reads the kernel record of a pid.
    Ok(unsafe { responsibility_get_pid_responsible_for_pid(pid) })
}

/// Sets each name of the settings that the env lacks. A copy outside a
/// bundle, the one that drives the test, has none.
pub(crate) fn load_settings() -> Result<()> {
    let Some(path) = settings_path()? else {
        return Ok(());
    };
    let text = match read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err).with_context(|| format!("failed to read {}", path.display())),
    };
    let settings: BTreeMap<String, String> = serde_json::from_str(&text)?;
    for (key, value) in settings {
        if var_os(&key).is_none() {
            // SAFETY: main calls this before any thread starts.
            unsafe { set_var(key, value) };
        }
    }
    Ok(())
}

/// `<folder>/<name>.app/Contents/MacOS/<exe>` keeps them in `<folder>`.
fn settings_path() -> Result<Option<PathBuf>> {
    let exe = current_exe()?;
    let mut up = exe.ancestors().skip(3);
    let bundle = up.next().filter(|bundle| bundle.extension() == Some(OsStr::new("app")));
    Ok(bundle.and(up.next()).map(|folder| folder.join(SETTINGS)))
}

pub(crate) fn report(line: &str) -> Result<()> {
    let path = var(REPORT).with_context(|| format!("{REPORT} is not set"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("failed to open {path}"))?;
    writeln!(file, "{line}")?;
    Ok(())
}

/// Writes `role=<role> pid=.. ppid=.. responsible=..`, then `reached` or
/// `blocked` with the last error.
pub(crate) fn reach(role: &str) -> Result<()> {
    let target: SocketAddr = var(TARGET).with_context(|| format!("{TARGET} is not set"))?.parse()?;
    let patience =
        Duration::from_secs(var(PATIENCE).with_context(|| format!("{PATIENCE} is not set"))?.parse()?);
    let me = format!(
        "role={role} pid={} ppid={} responsible={}",
        id(),
        parent_id(),
        responsible_pid()?
    );
    report(&me)?;
    let start = Instant::now();
    loop {
        match TcpStream::connect_timeout(&target, TRY_TIMEOUT) {
            Ok(_) => {
                return report(&format!(
                    "{me} reached {target} after {:.1} s",
                    start.elapsed().as_secs_f32()
                ));
            }
            Err(err) if start.elapsed() >= patience => {
                return report(&format!("{me} blocked from {target}: {err}"));
            }
            Err(_) => sleep(PAUSE),
        }
    }
}
