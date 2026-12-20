//! The text read on Wayland. `arboard` asks there for any `text/` type, so a
//! picture copied in a browser pastes as its `text/html`. This read takes only
//! a plain text type, and a clipboard without one holds no text.

use std::{collections::HashSet, io::Read};

use anyhow::{Result, anyhow};
use wl_clipboard_rs::paste::{self, ClipboardType, Error, MimeType, Seat};

/// The plain text types, best first.
const PLAIN_TEXT: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
    "TEXT",
];

/// The plain text of the Wayland clipboard. `None` when the session has no
/// Wayland clipboard to read, then `arboard` reads the X11 one.
pub(super) fn get_text() -> Option<Result<String>> {
    std::env::var_os("WAYLAND_DISPLAY")?;

    let offered = match paste::get_mime_types(ClipboardType::Regular, Seat::Unspecified) {
        Ok(offered) => offered,
        Err(Error::ClipboardEmpty | Error::NoMimeType) => {
            return Some(Err(anyhow!("The clipboard is empty")));
        }
        Err(err) => {
            log::debug!("No Wayland clipboard, the X11 one is read: {err}");
            return None;
        }
    };

    let Some(mime) = plain_text_type(&offered) else {
        return Some(Err(anyhow!("The clipboard holds no plain text")));
    };

    Some(read(mime))
}

fn plain_text_type(offered: &HashSet<String>) -> Option<&'static str> {
    PLAIN_TEXT.into_iter().find(|mime| offered.contains(*mime))
}

fn read(mime: &str) -> Result<String> {
    let (mut pipe, _) = paste::get_contents(
        ClipboardType::Regular,
        Seat::Unspecified,
        MimeType::Specific(mime),
    )?;
    let mut bytes = vec![];
    pipe.read_to_end(&mut bytes)?;
    Ok(String::from_utf8(bytes)?)
}

#[cfg(test)]
mod tests {
    use std::{collections::HashSet, process::Command};

    use anyhow::Result;

    use super::plain_text_type;
    use crate::system::Clipboard;

    fn offer(types: &[&str]) -> HashSet<String> {
        types.iter().map(ToString::to_string).collect()
    }

    /// What Firefox offers for a copied picture.
    #[test]
    fn a_picture_from_a_browser_has_no_plain_text() {
        let picture = offer(&[
            "text/html",
            "text/_moz_htmlinfo",
            "text/_moz_htmlcontext",
            "image/png",
            "image/jpeg",
            "text/ico",
            "SAVE_TARGETS",
        ]);
        assert_eq!(plain_text_type(&picture), None);
    }

    #[test]
    fn the_best_plain_text_type_is_read() {
        let rich = offer(&[
            "text/html",
            "text/plain",
            "text/plain;charset=utf-8",
            "UTF8_STRING",
        ]);
        assert_eq!(plain_text_type(&rich), Some("text/plain;charset=utf-8"));
        assert_eq!(plain_text_type(&offer(&["text/html", "STRING"])), Some("STRING"));
    }

    /// Reads only, the clipboard of the session stays as it is. A paste on
    /// KDE Plasma finds nothing when the read goes to the X11 clipboard of
    /// Xwayland.
    #[test]
    fn a_wayland_session_pastes_the_plain_text_wl_paste_reads() -> Result<()> {
        if std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return Ok(());
        }
        // No `wl-paste`, or an empty clipboard.
        let Ok(listed) = Command::new("wl-paste").arg("--list-types").output() else {
            return Ok(());
        };
        if !listed.status.success() {
            return Ok(());
        }
        let offered = String::from_utf8(listed.stdout)?.lines().map(ToString::to_string).collect();

        let Some(mime) = plain_text_type(&offered) else {
            assert!(
                Clipboard::get_text().is_err(),
                "a clipboard with no plain text pastes nothing"
            );
            if offered.contains("image/png") {
                assert!(
                    Clipboard::get_image()?.is_some(),
                    "the picture is pasted in the place of the text"
                );
            }
            return Ok(());
        };
        let read = Command::new("wl-paste").args(["--no-newline", "--type", mime]).output()?;
        assert_eq!(Clipboard::get_text()?, String::from_utf8(read.stdout)?);
        Ok(())
    }
}
