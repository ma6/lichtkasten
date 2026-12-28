//! Keeps the display awake during a slideshow (#26): macOS neither dims
//! the screen nor starts the screen saver while an activity says so. Also
//! keeps macOS from slowing down sorting in without a window (#119).

/// Starts (true) or ends (false) the slideshow's activity. Calling it
/// twice the same way changes nothing.
#[tauri::command]
pub fn keep_awake(on: bool) {
    #[cfg(target_os = "macos")]
    mac::set(on);
    #[cfg(not(target_os = "macos"))]
    let _ = on;
}

/// Work macOS should not slow down although no window is open; ends when
/// dropped.
pub struct Working {
    #[cfg(target_os = "macos")]
    activity: Option<mac::Activity>,
}

impl Working {
    pub fn begin() -> Working {
        Working {
            #[cfg(target_os = "macos")]
            activity: Some(mac::work()),
        }
    }
}

#[cfg(target_os = "macos")]
impl Drop for Working {
    fn drop(&mut self) {
        if let Some(activity) = self.activity.take() {
            activity.end();
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::Mutex;

    use objc2::rc::Retained;
    use objc2::runtime::{NSObjectProtocol, ProtocolObject};
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

    pub struct Activity(Retained<ProtocolObject<dyn NSObjectProtocol>>);

    // SAFETY: the token is only handed back to NSProcessInfo, which may be
    // called from any thread.
    unsafe impl Send for Activity {}

    impl Activity {
        pub fn end(self) {
            // SAFETY: the token beginActivity returned.
            unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
        }
    }

    pub fn work() -> Activity {
        let reason = NSString::from_str("Einsortieren");
        Activity(NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiated, &reason))
    }

    static ACTIVITY: Mutex<Option<Activity>> = Mutex::new(None);

    pub fn set(on: bool) {
        let mut current = ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
        let info = NSProcessInfo::processInfo();
        match (on, current.take()) {
            (true, None) => {
                let options = NSActivityOptions::IdleDisplaySleepDisabled | NSActivityOptions::UserInitiated;
                let token = info.beginActivityWithOptions_reason(options, &NSString::from_str("Diashow"));
                *current = Some(Activity(token));
            }
            (true, Some(running)) => *current = Some(running),
            (false, Some(activity)) => activity.end(),
            (false, None) => {}
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn starts_and_ends_once() {
            super::set(true);
            super::set(true);
            assert!(super::ACTIVITY.lock().unwrap().is_some());
            super::set(false);
            super::set(false);
            assert!(super::ACTIVITY.lock().unwrap().is_none());
        }
    }
}
