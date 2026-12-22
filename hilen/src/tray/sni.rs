//! A tray icon of Linux as a `StatusNotifierItem` on D-Bus through
//! [ksni](https://github.com/iovxw/ksni). The protocol tells where a click
//! was, not where the icon is.

use std::sync::Arc;

use anyhow::Result;
use ksni::{OfflineReason, TrayMethods};
use log::{info, warn};
use parking_lot::Mutex;

use super::{TrayClick, clicked, linux::Glyph, place::to_points};
use crate::{
    deps::hreads::{on_main, spawn},
    gm::{LossyConvert, flat::Point},
    window::Display,
};

struct Item {
    id:      u64,
    name:    String,
    tooltip: String,
    icon:    ksni::Icon,
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        self.name.clone()
    }

    fn title(&self) -> String {
        self.tooltip.clone()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.tooltip.clone(),
            ..Default::default()
        }
    }

    fn watcher_online(&self) {
        info!("A panel came up, it gets tray icon {}", self.id);
    }

    fn watcher_offline(&self, reason: OfflineReason) -> bool {
        info!(
            "No panel shows tray icon {}, it waits for one: {reason:?}",
            self.id
        );
        true
    }

    /// A click, on the thread of the D-Bus service, in physical pixels.
    fn activate(&mut self, x: i32, y: i32) {
        let id = self.id;
        on_main(move || {
            let point = to_points(Point::new(x.lossy_convert(), y.lossy_convert()), &Display::all());
            clicked(id, TrayClick { icon: None, point });
        });
    }
}

/// The service starts on a task, so the handle comes later. An icon dropped
/// before that is shut down as soon as the handle comes.
#[derive(Default)]
struct Slot {
    handle:  Option<ksni::Handle<Item>>,
    removed: bool,
    /// A picture that came before the handle.
    waiting: Option<ksni::Icon>,
}

pub(super) struct Sni {
    id:   u64,
    slot: Arc<Mutex<Slot>>,
}

impl Sni {
    pub(super) fn new(id: u64, glyph: &Glyph, tooltip: &str) -> Result<Self> {
        let item = Item {
            id,
            name: format!("hilen-tray-{}-{id}", std::process::id()),
            tooltip: tooltip.to_string(),
            icon: icon_of(glyph)?,
        };

        let slot = Arc::new(Mutex::new(Slot::default()));
        let task_slot = slot.clone();
        spawn(async move {
            // At a login the app can start before the panel of the desktop.
            match item.assume_sni_available(true).spawn().await {
                Ok(handle) => {
                    let mut slot = task_slot.lock();
                    if slot.removed {
                        drop(handle.shutdown());
                    } else {
                        info!("Tray icon {id} is on D-Bus");
                        if let Some(icon) = slot.waiting.take() {
                            update(id, handle.clone(), icon);
                        }
                        slot.handle = Some(handle);
                    }
                }
                Err(err) => warn!("Tray icon {id} did not go up: {err}"),
            }
        });
        Ok(Self { id, slot })
    }

    pub(super) fn set_glyph(&self, glyph: &Glyph) -> Result<()> {
        let icon = icon_of(glyph)?;
        let mut slot = self.slot.lock();
        match slot.handle.clone() {
            Some(handle) => update(self.id, handle, icon),
            None => slot.waiting = Some(icon),
        }
        Ok(())
    }
}

/// The glyph in the ARGB of the protocol.
fn icon_of(glyph: &Glyph) -> Result<ksni::Icon> {
    let mut pixels = glyph.pixels.clone();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    Ok(ksni::Icon {
        width:  i32::try_from(glyph.width)?,
        height: i32::try_from(glyph.height)?,
        data:   pixels,
    })
}

fn update(id: u64, handle: ksni::Handle<Item>, icon: ksni::Icon) {
    spawn(async move {
        if handle.update(move |item| item.icon = icon).await.is_none() {
            warn!("Tray icon {id} was gone before its new picture");
        }
    });
}

/// Dropping the item takes the icon away.
impl Drop for Sni {
    fn drop(&mut self) {
        let mut slot = self.slot.lock();
        slot.removed = true;
        if let Some(handle) = slot.handle.take() {
            drop(handle.shutdown());
        }
    }
}

#[cfg(test)]
mod test {
    use std::{
        env::{current_exe, var_os},
        process::Command,
        time::{Duration, Instant},
    };

    use anyhow::{Context, Result, ensure};
    use tokio::{
        sync::mpsc,
        time::{sleep, timeout},
    };
    use zbus::{connection::Builder, interface};

    use super::{Glyph, Sni};

    const NAME: &str = "tray::sni::test::a_panel_that_starts_after_the_app_gets_the_icon";
    /// Set in the copy of the test that runs on a session bus of its own, so
    /// the panel of the user never sees the icon.
    const OWN_BUS: &str = "HILEN_TRAY_TEST_BUS";
    const NO_PANEL_WAIT: Duration = Duration::from_secs(2);
    const PANEL_WAIT: Duration = Duration::from_secs(5);

    struct Panel {
        icons: mpsc::UnboundedSender<String>,
    }

    #[interface(name = "org.kde.StatusNotifierWatcher")]
    impl Panel {
        fn register_status_notifier_item(&self, service: String) {
            self.icons.send(service).expect("the test ended before the icon came");
        }

        #[zbus(property)]
        fn is_status_notifier_host_registered(&self) -> bool {
            !self.icons.is_closed()
        }
    }

    #[tokio::test]
    async fn a_panel_that_starts_after_the_app_gets_the_icon() -> Result<()> {
        if var_os(OWN_BUS).is_some() {
            return late_panel().await;
        }
        let run = Command::new("dbus-run-session")
            .arg("--")
            .arg(current_exe()?)
            .args(["--exact", NAME, "--nocapture"])
            .env(OWN_BUS, "1")
            .output()
            .context("dbus-run-session")?;
        let out = String::from_utf8_lossy(&run.stdout);
        // A wrong `NAME` runs no test at all, and that ends with a success too.
        ensure!(
            run.status.success() && out.contains("1 passed"),
            "{out}{}",
            String::from_utf8_lossy(&run.stderr)
        );
        Ok(())
    }

    async fn late_panel() -> Result<()> {
        let glyph = Glyph {
            width:  1,
            height: 1,
            pixels: vec![255; 4],
        };
        let sni = Sni::new(1, &glyph, "Test")?;
        let started = Instant::now();
        while sni.slot.lock().handle.is_none() && started.elapsed() < NO_PANEL_WAIT {
            sleep(Duration::from_millis(20)).await;
        }

        let (icons, mut registered) = mpsc::unbounded_channel();
        let panel = Builder::session()?
            .serve_at("/StatusNotifierWatcher", Panel { icons })?
            .name("org.kde.StatusNotifierWatcher")?
            .build()
            .await?;
        let icon = timeout(PANEL_WAIT, registered.recv())
            .await
            .context("the panel got no icon")?
            .context("the panel ended")?;
        ensure!(
            icon.starts_with("org.kde.StatusNotifierItem-"),
            "the icon is {icon}"
        );
        panel.close().await?;
        Ok(())
    }
}
