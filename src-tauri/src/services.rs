//! "In Lichtkasten öffnen" in the Finder's context menu for folders (#35).
//! The Finder offers no "Open With" for folders, so Lichtkasten provides a
//! service (Info.plist, NSServices). macOS calls `openFolder:userData:error:`
//! on the object registered here, with the chosen folders on a pasteboard;
//! they take the same way as folders dropped on the dock icon.

use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSPasteboard};
use objc2_foundation::{NSString, NSURL};
use tauri::AppHandle;

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the class is used
    // only on the main thread, where AppKit calls services.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LichtkastenServicesProvider"]
    #[ivars = AppHandle]
    struct Provider;

    impl Provider {
        #[unsafe(method(openFolder:userData:error:))]
        fn open_folder(&self, pasteboard: &NSPasteboard, _user_data: Option<&NSString>, _error: *mut *mut NSString) {
            crate::receive_paths(self.ivars(), file_paths(pasteboard));
        }
    }
);

impl Provider {
    fn new(mtm: MainThreadMarker, app: AppHandle) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(app);
        // SAFETY: NSObject's init on a freshly allocated object.
        unsafe { msg_send![super(this), init] }
    }
}

/// The file URLs on the pasteboard, as paths.
fn file_paths(pasteboard: &NSPasteboard) -> Vec<PathBuf> {
    let file_url = NSString::from_str("public.file-url");
    let Some(items) = pasteboard.pasteboardItems() else { return Vec::new() };
    items
        .iter()
        .filter_map(|item| item.stringForType(&file_url))
        .filter_map(|text| NSURL::URLWithString(&text))
        .filter_map(|url| url.path())
        .map(|path| PathBuf::from(path.to_string()))
        .collect()
}

/// Registers the provider. Call on the main thread, early in setup, so a
/// service that launched the app finds it.
pub fn register(app: &AppHandle) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let provider = Provider::new(mtm, app.clone());
    let application = NSApplication::sharedApplication(mtm);
    // SAFETY: the provider implements the message named in Info.plist.
    unsafe { application.setServicesProvider(Some(&provider)) };
    // AppKit does not retain the provider; it lives as long as the app.
    std::mem::forget(provider);
}

#[cfg(test)]
mod tests {
    #[test]
    fn info_plist_offers_the_service_for_folders_only() {
        let plist = include_str!("../Info.plist");
        let services = &plist[plist.find("<key>NSServices</key>").expect("NSServices in Info.plist")..];
        assert!(services.contains("<string>openFolder</string>"), "message matches openFolder:userData:error:");
        assert!(services.contains("<string>public.folder</string>"));
        assert!(!services.contains("public.image"), "photos have Open With already");
        assert!(services.contains("<string>In Lichtkasten öffnen</string>"));
        for strings in [
            include_str!("../InfoPlist/de.lproj/ServicesMenu.strings"),
            include_str!("../InfoPlist/en.lproj/ServicesMenu.strings"),
        ] {
            assert!(strings.contains("\"In Lichtkasten öffnen\" = "), "translation keyed by the plist title");
        }
    }
}
