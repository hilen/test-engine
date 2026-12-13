//! The icon in the tray of Linux. On GNOME it goes through the hilen GNOME
//! Shell extension, see `gnome/`, anywhere else and while that extension
//! does not run it is a `StatusNotifierItem` through ksni, see `sni.rs`.

use anyhow::Result;
use log::{debug, warn};
use tokio::{
    select,
    sync::{mpsc, oneshot},
};

use super::{gnome, sni::Sni, tinted_glyph};
use crate::deps::hreads::spawn;

/// The glyph of an icon in white RGBA, the color of the icons in a bar of
/// Linux.
pub(super) struct Glyph {
    pub(super) width:  u32,
    pub(super) height: u32,
    pub(super) pixels: Vec<u8>,
}

impl Glyph {
    fn of(png: &[u8]) -> Result<Self> {
        let (width, height, pixels) = tinted_glyph(png, [255, 255, 255])?;
        Ok(Self {
            width,
            height,
            pixels,
        })
    }
}

pub(super) struct LinuxIcon {
    stop:     Option<oneshot::Sender<()>>,
    pictures: mpsc::UnboundedSender<Glyph>,
}

impl LinuxIcon {
    pub(super) fn new(id: u64, png: &[u8], tooltip: &str) -> Result<Self> {
        let mut glyph = Glyph::of(png)?;
        let (stop, stopped) = oneshot::channel();
        let (pictures, mut new_pictures) = mpsc::unbounded_channel();
        let tooltip = tooltip.to_string();
        spawn(async move {
            let mut stopped = stopped;
            if gnome::wanted() {
                match gnome::serve(id, &mut glyph, &tooltip, &mut stopped, &mut new_pictures).await {
                    Ok(()) => return,
                    Err(err) => warn!(
                        "The hilen tray extension does not show tray icon {id}, it is an AppIndicator icon: {err:#}"
                    ),
                }
            }
            serve_sni(id, &glyph, &tooltip, stopped, new_pictures).await;
        });
        Ok(Self {
            stop: Some(stop),
            pictures,
        })
    }

    pub(super) fn set_icon(&mut self, png: &[u8]) -> Result<()> {
        let glyph = Glyph::of(png)?;
        if self.pictures.send(glyph).is_err() {
            warn!("The task of the tray icon ended, its new picture is dropped");
        }
        Ok(())
    }

    pub(super) fn remove(&mut self) {
        if let Some(stop) = self.stop.take()
            && stop.send(()).is_err()
        {
            debug!("The task of the tray icon ended before its removal");
        }
    }
}

async fn serve_sni(
    id: u64,
    glyph: &Glyph,
    tooltip: &str,
    mut stopped: oneshot::Receiver<()>,
    mut pictures: mpsc::UnboundedReceiver<Glyph>,
) {
    let sni = match Sni::new(id, glyph, tooltip) {
        Ok(sni) => sni,
        Err(err) => {
            warn!("Tray icon {id} did not go up: {err:#}");
            return;
        }
    };
    loop {
        select! {
            ended = &mut stopped => {
                if ended.is_err() {
                    debug!("Tray icon {id} was dropped without a removal");
                }
                break;
            }
            Some(glyph) = pictures.recv() => {
                if let Err(err) = sni.set_glyph(&glyph) {
                    warn!("Tray icon {id} kept its picture: {err:#}");
                }
            }
        }
    }
    drop(sni);
}
