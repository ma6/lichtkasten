//! Notifications about sorting in while no main window is open (#119).
//! Only in an app bundle: without one macOS ends the process when asked
//! for the notification centre.

use std::path::PathBuf;
use std::sync::OnceLock;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use tauri::AppHandle;

use super::journal::Message;

/// What a click does travels in the identifier, so it still works after
/// Lichtkasten was quit: `folder:<id>:<path>` opens the folder, anything
/// else the settings.
const FOLDER: &str = "folder:";
const SETTINGS: &str = "settings:";

fn identifier(message: &Message) -> String {
    match &message.folder {
        Some(folder) => format!("{FOLDER}{}:{folder}", uuid::Uuid::new_v4()),
        // The same folder's next problem replaces the last one.
        None => format!("{SETTINGS}{}", message.source),
    }
}

/// The folder a click opens; None for the settings.
fn folder_of(identifier: &str) -> Option<PathBuf> {
    let (_, folder) = identifier.strip_prefix(FOLDER)?.split_once(':')?;
    Some(PathBuf::from(folder))
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the ivar is Send
    // and Sync, so any thread may call.
    #[unsafe(super(NSObject))]
    #[name = "LichtkastenNotificationDelegate"]
    #[ivars = AppHandle]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// Shown although the settings window may be in front.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            done: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn clicked(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &block2::DynBlock<dyn Fn()>,
        ) {
            let id = response.notification().request().identifier().to_string();
            let app = self.ivars().clone();
            let _ = self.ivars().run_on_main_thread(move || clicked(&app, &id));
            done.call(());
        }
    }
);

fn clicked(app: &AppHandle, id: &str) {
    match folder_of(id) {
        // Gone or not connected: at least the window.
        Some(folder) if folder.is_dir() => crate::open_folder(app, folder, None),
        Some(_) => super::show_main(app),
        None => super::show_settings(app),
    }
}

/// Takes clicks. Call in setup: a click may have started the app.
pub fn start(app: &AppHandle) {
    static DELEGATE: OnceLock<Retained<Delegate>> = OnceLock::new();
    if !super::login::bundled() {
        return;
    }
    let delegate = DELEGATE.get_or_init(|| {
        let this = Delegate::alloc().set_ivars(app.clone());
        // SAFETY: NSObject's init on a freshly allocated object.
        unsafe { msg_send![super(this), init] }
    });
    // Held weakly by the centre; DELEGATE keeps it.
    UNUserNotificationCenter::currentNotificationCenter().setDelegate(Some(ProtocolObject::from_ref(&**delegate)));
}

/// Asks once whether Lichtkasten may show notifications; macOS remembers
/// the answer. Without them the menu bar icon still says what happened.
pub fn ask() {
    if !super::login::bundled() {
        return;
    }
    let done = RcBlock::new(|_: Bool, _: *mut NSError| {});
    UNUserNotificationCenter::currentNotificationCenter()
        .requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &done);
}

pub fn show(message: &Message) {
    if !super::login::bundled() {
        return;
    }
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&message.title));
    content.setBody(&NSString::from_str(&message.body));
    let id = NSString::from_str(&identifier(message));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
    UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(&request, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_finds_its_folder() {
        let mut message = Message {
            source: "/in".into(),
            title: String::new(),
            body: String::new(),
            folder: Some("/Fotos/2026: Sommer/07".into()),
        };
        assert_eq!(folder_of(&identifier(&message)), Some(PathBuf::from("/Fotos/2026: Sommer/07")));
        message.folder = None;
        assert_eq!(folder_of(&identifier(&message)), None);
    }
}
