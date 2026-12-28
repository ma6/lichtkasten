//! Starting with the Mac (#119): Lichtkasten itself as a login item, listed
//! in System Settings › General › Login Items, where it can be switched off
//! too. That choice is respected: registered only when the switch is turned
//! on, never again on its own.

use objc2_foundation::{NSAppleEventManager, NSBundle};
use objc2_service_management::{SMAppService, SMAppServiceStatus};

const fn code(text: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*text)
}
/// Apple Event codes (AERegistry.h): the launch, what it says about
/// itself, and "as a login item".
const OPEN_APPLICATION: u32 = code(b"oapp");
const PROPERTY_DATA: u32 = code(b"prdt");
const LAUNCHED_AS_LOGIN_ITEM: u32 = code(b"lgit");

/// Whether this is an app bundle. The bare dev binary is none, and macOS
/// knows neither login items nor notifications for it.
pub fn bundled() -> bool {
    NSBundle::mainBundle().bundlePath().to_string().ends_with(".app")
}

/// Whether macOS started the app on its own at login. Only true during
/// setup, while the launch event is being handled; false if in doubt.
pub fn launched_at_login() -> bool {
    let Some(event) = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent() else { return false };
    event.eventID() == OPEN_APPLICATION
        && event.paramDescriptorForKeyword(PROPERTY_DATA).is_some_and(|d| d.enumCodeValue() == LAUNCHED_AS_LOGIN_ITEM)
}

/// Whether Lichtkasten starts with the Mac; None if this build cannot.
pub fn enabled() -> Option<bool> {
    // SAFETY: plain calls without arguments; macOS 13 or later, as the app.
    bundled().then(|| unsafe { SMAppService::mainAppService().status() } == SMAppServiceStatus::Enabled)
}

/// Adds or removes the login item. A refusal shows in `enabled`.
pub fn set(on: bool) {
    if !bundled() {
        return;
    }
    // SAFETY: as above.
    unsafe {
        let service = SMAppService::mainAppService();
        let _ = if on { service.registerAndReturnError() } else { service.unregisterAndReturnError() };
    }
}

/// Adds it again after it was removed or switched off in System Settings;
/// what only the user can allow is opened there.
pub fn repair() {
    set(true);
    if enabled() == Some(false) {
        // SAFETY: as above.
        unsafe { SMAppService::openSystemSettingsLoginItems() };
    }
}
