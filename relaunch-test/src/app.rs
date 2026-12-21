//! The app in the bundle. The first build waits for the update and installs
//! it, the update reaches the local network and starts its child.

use std::{
    env::{current_exe, var},
    os::unix::process::parent_id,
    process::{Command, id},
    sync::OnceLock,
    thread,
};

use anyhow::{Context, Result, ensure};
use hilen::{
    App, AppRunner,
    dispatch::{after, on_main, spawn},
    refs::Own,
    system::{UpdatePhase, UpdateState, Updater},
    ui::{Container, Setup, UIManager, View},
};
use log::{error, info};

use crate::probe::{CHILD, DONE, ROLE, reach, report};

/// The hex of the public key that signed the update.
pub(crate) const KEY: &str = "RELAUNCH_TEST_KEY";
/// Set, the first build starts the update with a plain spawn, which keeps the
/// update tied to the first copy. The run then shows the bug.
pub(crate) const CONTROL: &str = "RELAUNCH_TEST_CONTROL";
pub(crate) const FIRST: &str = "first";
pub(crate) const UPDATE: &str = "update";
pub(crate) const BUILD: &str = if cfg!(feature = "update") { UPDATE } else { FIRST };

static UPDATE_KEY: OnceLock<Option<String>> = OnceLock::new();

#[derive(Default)]
pub(crate) struct RelaunchApp;

impl App for RelaunchApp {
    fn after_launch(&self) {
        if let Err(err) = launched() {
            error!("relaunch test: {err:#}");
        }
    }

    fn make_root_view(&self) -> Own<dyn View> {
        Container::new()
    }

    fn update_key(&self) -> Option<&'static str> {
        UPDATE_KEY.get_or_init(|| var(KEY).ok()).as_deref()
    }

    fn log_targets(&self) -> &'static [&'static str] {
        &["relaunch_test"]
    }
}

fn launched() -> Result<()> {
    info!("relaunch test: build {BUILD}, pid {}", id());
    if BUILD == UPDATE {
        thread::spawn(|| {
            if let Err(err) = reach_with_child() {
                error!("relaunch test: {err:#}");
            }
            on_main(AppRunner::stop);
        });
        return Ok(());
    }
    report(&format!("role={BUILD} pid={} ppid={}", id(), parent_id()))?;
    UpdateState::on_change(UIManager::root_view(), || {
        if UpdateState::get().phase() == UpdatePhase::Available {
            // Subscribers run inside a change of the state, and the install
            // is a change of its own.
            after(0.0, install);
        }
    });
    Ok(())
}

fn reach_with_child() -> Result<()> {
    reach(UPDATE)?;
    let status = Command::new(current_exe()?).env(ROLE, CHILD).status()?;
    ensure!(status.success(), "the child ended with {status}");
    report(DONE)
}

fn install() {
    if var(CONTROL).is_err() {
        UpdateState::install();
        return;
    }
    spawn(async {
        let result = install_alone().await;
        on_main(move || {
            if let Err(err) = result.and_then(|()| spawn_new_binary()) {
                error!("relaunch test: {err:#}");
            }
        });
    });
}

async fn install_alone() -> Result<()> {
    let info = Updater::check().await?.context("the manifest has no update")?;
    Updater::install(info).await
}

fn spawn_new_binary() -> Result<()> {
    Command::new(current_exe()?).spawn()?;
    AppRunner::stop();
    Ok(())
}
