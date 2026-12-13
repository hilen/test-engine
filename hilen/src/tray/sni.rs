//! A tray icon of Linux as a `StatusNotifierItem` on D-Bus through
//! [ksni](https://github.com/iovxw/ksni). The protocol tells where a click
//! was, not where the icon is.

use std::sync::Arc;

use anyhow::Result;
use ksni::TrayMethods;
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
            match item.spawn().await {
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
                Err(err) => warn!("Tray icon {id} did not go up, no tray host on D-Bus: {err}"),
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
