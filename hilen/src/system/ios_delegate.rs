//! The delegates of the app on iOS. winit starts `UIApplicationMain` with no
//! delegate, so the engine sets the one of the app when the launch is over,
//! in the notification of it. With the `push` feature it gets the device
//! token of APNs, see `push`.
//!
//! The links of the app come to the delegate of its scene, see `links`. UIKit
//! makes that one by itself from its name in the scene manifest, which
//! `hilen-mobile` writes into the `Info.plist`.

use log::{debug, warn};
use objc2::{
    ClassType, MainThreadMarker, MainThreadOnly, class, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol},
    sel,
};
#[cfg(feature = "push")]
use objc2_foundation::{NSData, NSError};
use objc2_foundation::{NSSet, NSString, NSUserActivity};
use objc2_ui_kit::{UIOpenURLContext, UIScene, UISceneConnectionOptions, UISceneDelegate, UISceneSession};

use crate::system::links::ios as links;

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class has no
    // Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HilenAppDelegate"]
    struct AppDelegate;

    impl AppDelegate {
        #[unsafe(method(didFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &AnyObject) {
            // SAFETY: the shared application exists once it has launched.
            let app: Retained<AnyObject> = unsafe { msg_send![class!(UIApplication), sharedApplication] };
            let current: Option<Retained<AnyObject>> = unsafe { msg_send![&app, delegate] };
            if current.is_some() {
                warn!("the app has a delegate already, it gets no push");
                return;
            }
            // SAFETY: the delegate property does not keep the object, and
            // this one is never released, see `install`.
            unsafe {
                let _: () = msg_send![&app, setDelegate: self];
            }

            #[cfg(feature = "push")]
            crate::push::ios::launched(self.mtm());
        }

        #[cfg(feature = "push")]
        #[unsafe(method(application:didRegisterForRemoteNotificationsWithDeviceToken:))]
        fn registered(&self, _app: &AnyObject, token: &NSData) {
            crate::push::ios::registered(token);
        }

        #[cfg(feature = "push")]
        #[unsafe(method(application:didFailToRegisterForRemoteNotificationsWithError:))]
        fn register_failed(&self, _app: &AnyObject, error: &NSError) {
            crate::push::ios::register_failed(error);
        }
    }
);

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class has no
    // Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HilenSceneDelegate"]
    struct SceneDelegate;

    unsafe impl NSObjectProtocol for SceneDelegate {}

    // UIKit ends the app when the class of the manifest does not name this
    // protocol.
    unsafe impl UISceneDelegate for SceneDelegate {
        #[unsafe(method(scene:willConnectToSession:options:))]
        fn will_connect(
            &self,
            _scene: &UIScene,
            _session: &UISceneSession,
            options: &UISceneConnectionOptions,
        ) {
            links::connected(options);
        }

        #[unsafe(method(scene:openURLContexts:))]
        fn open_urls(&self, _scene: &UIScene, contexts: &NSSet<UIOpenURLContext>) {
            links::open_urls(contexts, "openURL of iOS");
        }

        #[unsafe(method(scene:continueUserActivity:))]
        fn continue_activity(&self, _scene: &UIScene, activity: &NSUserActivity) {
            links::continue_activity(activity, "a universal link of iOS");
        }
    }
);

/// Runs before the event loop starts `UIApplicationMain`, on the main
/// thread. A hot build runs in a loader app that launched long ago and has
/// its own delegate, it gets no link and no push.
pub(crate) fn install() {
    let Some(mtm) = MainThreadMarker::new() else {
        warn!("the app delegate needs the main thread, the app gets no link and no push");
        return;
    };
    // SAFETY: nil before `UIApplicationMain`.
    let running: Option<Retained<AnyObject>> = unsafe { msg_send![class!(UIApplication), sharedApplication] };
    if running.is_some() {
        debug!("the app runs inside another one, it gets no link and no push");
        return;
    }
    // The first use of a class registers it, and UIKit finds this one by its
    // name only after that.
    debug!(
        "the links come to {}",
        SceneDelegate::class().name().to_string_lossy()
    );
    // SAFETY: `init` of NSObject, and the observer method takes 1 object,
    // the notification.
    unsafe {
        let delegate: Retained<AppDelegate> = msg_send![AppDelegate::alloc(mtm), init];
        let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
        let name = NSString::from_str("UIApplicationDidFinishLaunchingNotification");
        let _: () = msg_send![
            &center,
            addObserver: &*delegate,
            selector: sel!(didFinishLaunching:),
            name: &*name,
            object: None::<&AnyObject>
        ];
        // Neither the center nor the application keeps the delegate, and it
        // has to answer for the whole life of the app.
        std::mem::forget(delegate);
    }
}
