use std::ptr;

use objc2_core_foundation::{
    kCFUserNotificationDefaultResponse, kCFUserNotificationPlainAlertLevel, CFString,
    CFUserNotification, CFURL,
};

use crate::log;
use crate::update::bundle_path;

const NO_TIMEOUT: f64 = 0.0;
const RESPONSE_MASK: usize = 0b11;

/// Shows a system alert and blocks the calling thread until the user closes it.
pub fn show(title: &str, message: &str) {
    ask(title, message, "OK", None);
}

/// Shows a system alert and blocks the calling thread until the user responds, returning `true`
/// when the user picks `confirm`. macOS draws this alert in another process. An `NSAlert` would
/// leave about 8 MB in Gori after it closes.
pub fn ask(title: &str, message: &str, confirm: &str, cancel: Option<&str>) -> bool {
    let icon = CFURL::from_file_path(bundle_path().join("Contents/Resources/Gori.icns"));
    let title = CFString::from_str(title);
    let message = CFString::from_str(message);
    let confirm = CFString::from_str(confirm);
    let cancel = cancel.map(CFString::from_str);
    let mut response = 0;
    let status = unsafe {
        CFUserNotification::display_alert(
            NO_TIMEOUT,
            kCFUserNotificationPlainAlertLevel,
            icon.as_deref(),
            None,
            None,
            Some(&title),
            Some(&message),
            Some(&confirm),
            cancel.as_deref(),
            None,
            ptr::from_mut(&mut response),
        )
    };
    if status != 0 {
        log::write(&format!("an alert could not be shown: {status}"));
        return false;
    }
    response & RESPONSE_MASK == kCFUserNotificationDefaultResponse
}
