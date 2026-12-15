//! The text record of an announce: the id and the name of the app, and the
//! process and the machine it runs in, so a list of apps tells which
//! process each one is.

use std::process;

pub(crate) const APP_ID: &str = "app_id";
pub(crate) const NAME: &str = "name";
pub(crate) const PID: &str = "pid";
pub(crate) const MACHINE: &str = "machine";

/// A DNS label holds 63 bytes, and the whole entry of a text record 255.
const MACHINE_LEN: usize = 63;

/// The entries an app announces with, also for a tool that announces an app
/// in its place, which then tells its own process.
pub(crate) fn announce_text(app_id: &str, name: &str) -> Vec<(&'static str, String)> {
    let mut text = vec![
        (APP_ID, app_id.to_string()),
        (NAME, name.to_string()),
        (PID, process::id().to_string()),
    ];
    if let Some(machine) = machine() {
        text.push((MACHINE, machine));
    }
    text
}

fn machine() -> Option<String> {
    let mut name = host_name()?.trim_end_matches(".local").to_string();
    while name.len() > MACHINE_LEN {
        name.pop();
    }
    (!name.is_empty()).then_some(name)
}

#[cfg(unix)]
fn host_name() -> Option<String> {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer lives over the call and its length goes with it.
    let failed = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) } != 0;
    if failed {
        return None;
    }
    let end = buffer.iter().position(|&byte| byte == 0)?;
    String::from_utf8(buffer[..end].to_vec()).ok()
}

#[cfg(windows)]
fn host_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

#[cfg(test)]
mod test {
    use std::process;

    use super::{APP_ID, MACHINE, NAME, PID, announce_text};

    #[test]
    fn an_announce_tells_the_process_and_the_machine() {
        let text = announce_text("ABCDEF", "codeloom");
        let value = |key| text.iter().find(|(entry, _)| *entry == key).map(|(_, value)| value.as_str());
        assert_eq!(value(APP_ID), Some("ABCDEF"));
        assert_eq!(value(NAME), Some("codeloom"));
        assert_eq!(value(PID), Some(process::id().to_string().as_str()));
        let machine = value(MACHINE).unwrap();
        assert!(!machine.is_empty() && machine.len() <= 63);
        assert_eq!(machine.strip_suffix(".local"), None);
    }
}
