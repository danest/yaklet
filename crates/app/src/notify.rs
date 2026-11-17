//! Telling people about messages they aren't looking at: a macOS
//! notification for each direct message and mention, and on the Dock icon
//! the number of those not yet read.
//!
//! macOS lets only an app bundle post notifications, so a bare binary
//! (`cargo run`) gets the Dock count and nothing else. `script/app` runs a
//! development build as an app, notifications and all.

use std::collections::{HashMap, HashSet};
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

    /// A notification's name: its conversation's key, then its message.
    fn notification_id(&self, message_id: i64) -> String {
        format!("{}/{message_id}", self.key())
    }

    /// The conversation and message a notification is about, from its
    /// name.
    fn from_notification_id(id: &str) -> Option<(Thread, i64)> {
        let mut parts = id.splitn(4, '/');
        let thread = Thread {
            user_id: parts.next()?.to_string(),
            workspace_id: parts.next()?.to_string(),
            channel_id: parts.next()?.to_string(),
        };
        Some((thread, parts.next()?.parse().ok()?))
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
    #[cfg(target_os = "macos")]
    macos::show(
        &notice.to.notification_id(notice.message_id),
        &notice.to.key(),
        &notice.title,
        &notice.body,
    );
    #[cfg(not(target_os = "macos"))]
    let _ = notice;
}

/// Takes away a conversation's notifications about messages up to
/// `message_id`, now they've been read. Asks the Notification Center which
/// it has, so those from before the app last started go too.
pub fn forget(thread: &Thread, message_id: i64) {
    let thread = thread.clone();
    remove_where(move |shown, shown_message| *shown == thread && shown_message <= message_id);
}

/// Takes away the notification about a message, which was deleted.
pub fn forget_message(thread: &Thread, message_id: i64) {
    let thread = thread.clone();
    remove_where(move |shown, shown_message| *shown == thread && shown_message == message_id);
}

/// Takes away `user_id`'s notifications in `workspace_id` about channels
/// with nothing unread any more, read elsewhere while the app was closed.
pub fn tidy(user_id: &str, workspace_id: &str, unread: HashSet<String>) {
    let (user_id, workspace_id) = (user_id.to_string(), workspace_id.to_string());
    remove_where(move |shown, _| {
        shown.user_id == user_id
            && shown.workspace_id == workspace_id
            && !unread.contains(&shown.channel_id)
    });
}

/// Takes away the notifications in the Notification Center for which
/// `gone` says yes, given each one's conversation and message.
fn remove_where(gone: impl Fn(&Thread, i64) -> bool + 'static) {
    #[cfg(target_os = "macos")]
    macos::remove_where(move |id| {
        Thread::from_notification_id(id).is_some_and(|(thread, message)| gone(&thread, message))
    });
    #[cfg(not(target_os = "macos"))]
    let _ = gone;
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
    use std::ptr::NonNull;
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
                if let Some((thread, _)) = Thread::from_notification_id(&id) {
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

    pub fn show(id: &str, thread: &str, title: &str, body: &str) {
        let Some(center) = center() else {
            return;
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
    }

    /// Removes the delivered notifications whose names `gone` picks. The
    /// center answers on a queue of its own, which `gone` runs on.
    pub fn remove_where(gone: impl Fn(&str) -> bool + 'static) {
        let Some(center) = center() else {
            return;
        };
        let done = RcBlock::new(move |delivered: NonNull<NSArray<UNNotification>>| {
            // SAFETY: the center passes an array that lives through the call.
            let delivered = unsafe { delivered.as_ref() };
            let ids: Vec<Retained<NSString>> = (0..delivered.count())
                .map(|ix| delivered.objectAtIndex(ix).request().identifier())
                .filter(|id| gone(&id.to_string()))
                .collect();
            if !ids.is_empty() {
                UNUserNotificationCenter::currentNotificationCenter()
                    .removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(
                        &ids,
                    ));
            }
        });
        center.getDeliveredNotificationsWithCompletionHandler(&done);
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
        let id = thread.notification_id(42);
        assert_eq!(id, "u1/dev-team/c9/42");
        assert_eq!(Thread::from_notification_id(&id), Some((thread, 42)));
        assert_eq!(Thread::from_notification_id("u1/dev-team/c9"), None);
        assert_eq!(Thread::from_notification_id("u1/dev-team/c9/x"), None);
    }

    #[test]
    fn the_dock_counts_up_to_99() {
        assert_eq!(badge_label(0), None);
        assert_eq!(badge_label(7).as_deref(), Some("7"));
        assert_eq!(badge_label(100).as_deref(), Some("99+"));
    }
}
