use objc2_app_kit::NSWorkspace;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

/// Reports whether an app has turned on secure input, which hides every key press from Gori.
pub fn is_on() -> bool {
    unsafe { IsSecureEventInputEnabled() != 0 }
}

// macOS also gives a process id for secure input, but that is the app in front even when a
// background app turned it on.
pub fn front_app_name() -> String {
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .and_then(|app| app.localizedName())
        .map_or_else(|| "unknown".to_string(), |name| name.to_string())
}
