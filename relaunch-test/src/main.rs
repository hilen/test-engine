//! The self update of a Mac app, from a start like a double click to a new
//! copy that is its own app and reaches the local network, with a program it
//! starts. A run from a terminal drives the test, see `driver.rs`. The bundle
//! runs the same binary as the app, and the app runs it once more as its child.

#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod driver;
#[cfg(target_os = "macos")]
mod probe;

#[cfg(target_os = "macos")]
use std::env::var;

#[cfg(target_os = "macos")]
use anyhow::Result;
#[cfg(target_os = "macos")]
use hilen::App;

#[cfg(target_os = "macos")]
use crate::{
    app::RelaunchApp,
    driver::drive,
    probe::{APP, CHILD, ROLE, load_settings, reach},
};

#[cfg(target_os = "macos")]
hilen::register_app!(RelaunchApp);

#[cfg(target_os = "macos")]
fn main() -> Result<()> {
    load_settings()?;
    match var(ROLE).as_deref() {
        Ok(APP) => {
            RelaunchApp::start();
            Ok(())
        }
        Ok(CHILD) => reach(CHILD),
        _ => drive(),
    }
}

#[cfg(not(target_os = "macos"))]
fn main() -> Result<(), &'static str> {
    Err("the relaunch test needs LaunchServices, it runs only on macOS")
}
