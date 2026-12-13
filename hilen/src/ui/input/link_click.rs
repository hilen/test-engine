//! The middle click and the Cmd or Ctrl click on a view with a link, see
//! `ViewLink`. Each opens the link apart from the app, the way a browser
//! opens a link in a new tab. The press and the release have to land on the
//! same link, like a click on a web page.

use std::sync::atomic::{AtomicBool, Ordering};

use plat::Platform;

use crate::{
    deps::refs::{Weak, main_lock::MainLock},
    gm::flat::Point,
    system::{Router, is_safe_link, open_url},
    ui::{Input, MouseButton, Touch, TouchStack, UIEvent, ViewLink, ViewSubviews},
};

static ON_CLICK: UIEvent<String> = UIEvent::const_new();

static OPENS: AtomicBool = AtomicBool::new(true);

/// The button of a press the click took and the link under it.
static PRESSED: MainLock<(MouseButton, String)> = MainLock::new();

pub struct LinkClick;

impl LinkClick {
    /// Calls `action` with the link of each link click while `subscriber`
    /// lives, before the link opens.
    pub fn on_click<U: ?Sized>(subscriber: Weak<U>, action: impl FnMut(String) + Send + 'static) {
        ON_CLICK.val(subscriber, action);
    }

    /// Whether a link click opens the link, on by default. Off, it only
    /// fires `on_click`, for a test or an app that opens links its own way.
    pub fn set_opens(opens: bool) {
        OPENS.store(opens, Ordering::Relaxed);
    }

    /// Takes the press and the release of a link click, so no view sees
    /// them. True when it took `touch`.
    pub(crate) fn swallow(touch: &Touch) -> bool {
        if touch.is_began() {
            PRESSED.clear();
            let Some(link) = link_at(touch.position) else {
                return false;
            };
            let takes = match touch.button {
                MouseButton::Middle => true,
                MouseButton::Left => Input::command_held() && opens_apart(&link),
                _ => false,
            };
            if takes {
                PRESSED.set((touch.button, link));
            }
            return takes;
        }

        if !touch.is_ended() || PRESSED.try_get().is_none_or(|(button, _)| *button != touch.button) {
            return false;
        }
        let Some((_, link)) = PRESSED.take() else {
            return false;
        };
        if link_at(touch.position).as_deref() == Some(link.as_str()) {
            open(link);
        } else {
            log::debug!("a link click on {link} let go off the link, nothing opens");
        }
        true
    }
}

/// The link of the view a left press at `point` goes to, or of the nearest
/// view around it with a link, like a row around its label.
fn link_at(point: Point) -> Option<String> {
    let mut view = TouchStack::press_view_at(point)?;
    while view.is_ok() {
        if let Some(link) = view.link() {
            return Some(link.to_owned());
        }
        view = *view.superview();
    }
    None
}

/// Whether the link has a place apart from the app: any link in a browser,
/// which opens a new tab, elsewhere only an address the system browser
/// opens. A Cmd or Ctrl click on a path of the page outside a browser stays
/// a plain tap.
fn opens_apart(link: &str) -> bool {
    Platform::WASM || is_safe_link(link)
}

fn open(link: String) {
    log::info!("a link click opens {link}");
    ON_CLICK.trigger(link.clone());
    if !OPENS.load(Ordering::Relaxed) {
        return;
    }
    let address = if is_safe_link(&link) {
        Some(link.clone())
    } else {
        Router::tab_address(&link)
    };
    let Some(address) = address else {
        log::debug!("the link {link} is a path of the page, it has no tab here");
        return;
    };
    if let Err(err) = open_url(&address) {
        log::warn!("Failed to open the link {address}: {err}");
    }
}
