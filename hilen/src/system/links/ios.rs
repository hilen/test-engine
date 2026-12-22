//! An iPhone opens the app for a universal link, an https link of a domain
//! that `[links]` of `te.toml` names, and for a link of the url scheme.
//! `hilen-mobile` writes the associated domains entitlement and the scheme.
//! iOS gives such a link to the delegate of the scene, which is in
//! `ios_delegate`: the link of a cold start in the options of the connect,
//! any later one as `scene:openURLContexts:` or
//! `scene:continueUserActivity:`.

use log::{debug, warn};
use objc2::{msg_send, rc::Retained};
use objc2_foundation::{NSSet, NSUserActivity};
use objc2_ui_kit::{UIOpenURLContext, UISceneConnectionOptions};

const BROWSING_WEB: &str = "NSUserActivityTypeBrowsingWeb";

/// The scene connects, `options` hold the link that started the app.
pub(crate) fn connected(options: &UISceneConnectionOptions) {
    const SOURCE: &str = "the launch of iOS";
    // The headers of UIKit promise both sets, and iOS 27 gives nil for a start
    // with no link. The typed getters panic on it.
    // SAFETY: these are the types of the 2 properties.
    let (contexts, activities): (
        Option<Retained<NSSet<UIOpenURLContext>>>,
        Option<Retained<NSSet<NSUserActivity>>>,
    ) = unsafe {
        (
            msg_send![options, URLContexts],
            msg_send![options, userActivities],
        )
    };
    if let Some(contexts) = contexts {
        open_urls(&contexts, SOURCE);
    }
    for activity in activities.iter().flatten() {
        continue_activity(&activity, SOURCE);
    }
}

pub(crate) fn open_urls(contexts: &NSSet<UIOpenURLContext>, source: &str) {
    for context in contexts {
        match context.URL().absoluteString() {
            Some(url) => super::receive(url.to_string(), source),
            None => warn!("{source} gave a link with no text"),
        }
    }
}

/// A user activity that is no web page is dropped.
pub(crate) fn continue_activity(activity: &NSUserActivity, source: &str) {
    let kind = activity.activityType();
    if kind.to_string() != BROWSING_WEB {
        debug!("a user activity of another kind, {kind}");
        return;
    }
    match activity.webpageURL().and_then(|url| url.absoluteString()) {
        Some(url) => super::receive(url.to_string(), source),
        None => warn!("{source} gave a web page with no link"),
    }
}
