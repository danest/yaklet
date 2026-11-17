//! Telling people about messages they aren't looking at: a macOS
//! notification for each direct message and mention, and on the Dock icon
//! the number of those not yet read.
//!
//! macOS lets only an app bundle post notifications, so a bare binary
//! (`cargo run`) gets the Dock count and nothing else. `script/app` runs a
//! development build as an app, notifications and all.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// A notification to show.
pub struct Notice<'a> {
    pub to: &'a Thread,
    pub message_id: i64,
    pub title: String,
    pub body: String,
}

/// A conversation as notifications know it: whose window it's in, and
/// where. A clicked notification gives one back, to open.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Thread {
    pub user_id: String,
    pub workspace_id: String,
    pub channel_id: String,
}

impl Thread {
    /// Names the notification Center groups by, and that a clicked
    /// notification's own name starts with. Ids never contain a `/`.
    fn key(&self) -> String {
        format!("{}/{}/{}", self.user_id, self.workspace_id, self.channel_id)
    }

    fn from_key(key: &str) -> Option<Thread> {
        let mut parts = key.splitn(4, '/');
        Some(Thread {
            user_id: parts.next()?.to_string(),
            workspace_id: parts.next()?.to_string(),
            channel_id: parts.next()?.to_string(),
        })
    }
}

/// Clicked notifications, to open their conversations.
fn clicks() -> &'static (
    async_channel::Sender<Thread>,
    async_channel::Receiver<Thread>,
) {
    static CLICKS: OnceLock<(
        async_channel::Sender<Thread>,
        async_channel::Receiver<Thread>,
    )> = OnceLock::new();
    CLICKS.get_or_init(async_channel::unbounded)
}

/// The notifications shown for each conversation that are still in the
/// Notification Center, to take away once it's read.
static SHOWN: Mutex<Option<HashMap<String, Vec<String>>>> = Mutex::new(None);

/// Gets ready to show notifications, if this is an app bundle, and
/// returns the conversations of those clicked. Call once, at startup.
pub fn start() -> async_channel::Receiver<Thread> {
    #[cfg(target_os = "macos")]
    macos::start();
    clicks().1.clone()
}

/// Asks permission to show notifications, once a run: macOS asks the person
/// only the first time, and refuses a second request while the first is
/// waiting for an answer.
pub fn ask_permission() {
    static ASKED: std::sync::Once = std::sync::Once::new();
    #[cfg(target_os = "macos")]
    ASKED.call_once(macos::ask_permission);
    #[cfg(not(target_os = "macos"))]
    ASKED.call_once(|| {});
}

pub fn show(notice: Notice) {
    let thread = notice.to.key();
    let id = format!("{thread}/{}", notice.message_id);
    #[cfg(target_os = "macos")]
    if !macos::show(&id, &thread, &notice.title, &notice.body) {
        return;
    }
    let mut shown = SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    shown
        .get_or_insert_with(HashMap::new)
        .entry(thread)
        .or_default()
        .push(id);
}

/// Takes away a conversation's notifications once it's been read.
pub fn forget(thread: &Thread) {
    let ids = SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_mut()
        .and_then(|shown| shown.remove(&thread.key()));
    #[cfg(target_os = "macos")]
    if let Some(ids) = ids {
        macos::remove(&ids);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = ids;
}

/// One window's share of the count on the Dock icon. The icon shows the
/// total, so every person signed in (in development, one per window) adds
/// theirs; dropping it takes its share away.
pub struct Badge {
    key: u64,
}

static BADGES: Mutex<Option<HashMap<u64, u32>>> = Mutex::new(None);

impl Badge {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Badge {
            key: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }

    pub fn set(&self, count: u32) {
        Self::update(|badges| {
            if count == 0 {
                badges.remove(&self.key)
            } else {
                badges.insert(self.key, count)
            }
        });
    }

    fn update(change: impl FnOnce(&mut HashMap<u64, u32>) -> Option<u32>) {
        let total = {
            let mut badges = BADGES
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let badges = badges.get_or_insert_with(HashMap::new);
            change(badges);
            badges.values().sum::<u32>()
        };
        #[cfg(target_os = "macos")]
        macos::set_badge(total);
        #[cfg(not(target_os = "macos"))]
        let _ = total;
    }
}

impl Drop for Badge {
    fn drop(&mut self) {
        Self::update(|badges| badges.remove(&self.key));
    }
}

/// What the Dock shows for `count`.
pub fn badge_label(count: u32) -> Option<String> {
    match count {
        0 => None,
        1..=99 => Some(count.to_string()),
        _ => Some("99+".to_string()),
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::sync::OnceLock;

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{AnyThread, MainThreadMarker, define_class, msg_send};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
        UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
        UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
    };

    use super::{Thread, badge_label, clicks};

    /// Whether this is an app bundle. Asking a bare binary for its
    /// notification center throws, which would end the app.
    fn bundled() -> bool {
        static BUNDLED: OnceLock<bool> = OnceLock::new();
        *BUNDLED.get_or_init(|| {
            let bundle = NSBundle::mainBundle();
            bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
        })
    }

    fn center() -> Option<Retained<UNUserNotificationCenter>> {
        bundled().then(UNUserNotificationCenter::currentNotificationCenter)
    }

    define_class!(
        /// Shows notifications while yaklet is in front too (whether one is
        /// wanted was decided before it was posted), and hears clicks.
        #[unsafe(super(NSObject))]
        #[name = "YakletNotificationDelegate"]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl UNUserNotificationCenterDelegate for Delegate {
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &UNUserNotificationCenter,
                _notification: &UNNotification,
                done: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                done.call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List
                    | UNNotificationPresentationOptions::Sound,));
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(
                &self,
                _center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                done: &block2::DynBlock<dyn Fn()>,
            ) {
                let id = response.notification().request().identifier().to_string();
                if let Some(thread) = Thread::from_key(&id) {
                    let _ = clicks().0.try_send(thread);
                }
                done.call(());
            }
        }
    );

    pub fn start() {
        let Some(center) = center() else {
            return;
        };
        let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(), init] };
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The center holds its delegate weakly, and this one is needed for
        // as long as the app runs.
        std::mem::forget(delegate);
    }

    pub fn ask_permission() {
        let Some(center) = center() else {
            return;
        };
        let done = RcBlock::new(|_granted: Bool, _error: *mut NSError| {});
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &done,
        );
    }

    /// Posts a notification, returning whether it could.
    pub fn show(id: &str, thread: &str, title: &str, body: &str) -> bool {
        let Some(center) = center() else {
            return false;
        };
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        content.setThreadIdentifier(&NSString::from_str(thread));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(id),
            &content,
            None,
        );
        center.addNotificationRequest_withCompletionHandler(&request, None);
        true
    }

    pub fn remove(ids: &[String]) {
        let Some(center) = center() else {
            return;
        };
        let ids: Vec<Retained<NSString>> = ids.iter().map(|id| NSString::from_str(id)).collect();
        center.removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(&ids));
    }

    pub fn set_badge(count: u32) {
        let Some(main_thread) = MainThreadMarker::new() else {
            return;
        };
        let label = badge_label(count).map(|label| NSString::from_str(&label));
        NSApplication::sharedApplication(main_thread)
            .dockTile()
            .setBadgeLabel(label.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clicked_notification_names_its_conversation() {
        let thread = Thread {
            user_id: "u1".into(),
            workspace_id: "dev-team".into(),
            channel_id: "c9".into(),
        };
        let id = format!("{}/{}", thread.key(), 42);
        assert_eq!(Thread::from_key(&id), Some(thread));
        assert_eq!(Thread::from_key("u1/dev-team"), None);
    }

    #[test]
    fn the_dock_counts_up_to_99() {
        assert_eq!(badge_label(0), None);
        assert_eq!(badge_label(7).as_deref(), Some("7"));
        assert_eq!(badge_label(100).as_deref(), Some("99+"));
    }
}
