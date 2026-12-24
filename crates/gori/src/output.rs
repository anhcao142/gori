use gori_core::Edit;
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventTapProxy, CGKeyCode};

// No key has this code. With the code of a key that is held down, macOS marks the text as an
// autorepeat of that key, and many apps drop it. 0x7F is the Power key, and its text is lost too.
const TEXT_KEYCODE: CGKeyCode = 0x44;
const BACKSPACE_KEYCODE: CGKeyCode = 0x33;
const MAX_CHUNK_LEN: usize = 20;
const NARROW_NO_BREAK_SPACE: &str = "\u{202F}";

const BROWSER_BUNDLE_ID_PREFIXES: [&str; 9] = [
    "com.apple.Safari",
    "com.avast.browser",
    "com.brave.Browser",
    "com.google.Chrome",
    "com.microsoft.edgemac",
    "com.operasoftware.Opera",
    "com.vivaldi.Vivaldi",
    "company.thebrowser.Browser",
    "org.mozilla.firefox",
];

/// Sends synthetic backspace and Unicode key events through the event tap to apply `edit` to
/// the frontmost app.
pub fn post_edit(proxy: CGEventTapProxy, edit: &Edit) {
    let mut backspace_count = edit.backspaces;
    if backspace_count > 0 && is_browser_frontmost() {
        // Browsers select the part of the address they complete, so the first backspace would
        // only remove that selection. This character replaces it and is then deleted.
        post_text(proxy, NARROW_NO_BREAK_SPACE);
        backspace_count += 1;
    }
    for _ in 0..backspace_count {
        post_key(proxy, BACKSPACE_KEYCODE, None);
    }
    post_text(proxy, &edit.insert);
}

fn post_text(proxy: CGEventTapProxy, text: &str) {
    for chunk in utf16_chunks(text) {
        post_key(proxy, TEXT_KEYCODE, Some(&chunk));
    }
}

fn post_key(proxy: CGEventTapProxy, keycode: CGKeyCode, text: Option<&[u16]>) {
    for is_down in [true, false] {
        let Some(event) = CGEvent::new_keyboard_event(None, keycode, is_down) else {
            return;
        };
        // A new event starts with the modifiers that are held right now.
        CGEvent::set_flags(Some(&event), CGEventFlags::empty());
        if let Some(text) = text {
            set_text(&event, text);
        }
        post(proxy, &event);
    }
}

fn set_text(event: &CGEvent, text: &[u16]) {
    unsafe {
        CGEvent::keyboard_set_unicode_string(Some(event), text.len() as _, text.as_ptr());
    }
}

fn post(proxy: CGEventTapProxy, event: &CGEvent) {
    unsafe { CGEvent::tap_post_event(proxy, Some(event)) };
}

fn utf16_chunks(text: &str) -> Vec<Vec<u16>> {
    let mut chunks = Vec::new();
    let mut chunk = Vec::new();
    for character in text.chars() {
        if chunk.len() + character.len_utf16() > MAX_CHUNK_LEN {
            chunks.push(std::mem::take(&mut chunk));
        }
        chunk.extend_from_slice(character.encode_utf16(&mut [0; 2]));
    }
    if !chunk.is_empty() {
        chunks.push(chunk);
    }
    chunks
}

fn is_browser_frontmost() -> bool {
    // AppKit drains its own pool only when the app gets an event, which is rare for a menu bar app.
    autoreleasepool(|_| {
        let bundle_id = NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .and_then(|app| app.bundleIdentifier());
        bundle_id.is_some_and(|bundle_id| is_browser(&bundle_id.to_string()))
    })
}

fn is_browser(bundle_id: &str) -> bool {
    BROWSER_BUNDLE_ID_PREFIXES
        .iter()
        .any(|prefix| bundle_id.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk_lens(text: &str) -> Vec<usize> {
        utf16_chunks(text).iter().map(Vec::len).collect()
    }

    fn joined_chunks(text: &str) -> String {
        String::from_utf16(&utf16_chunks(text).concat()).unwrap()
    }

    #[test]
    fn empty_text_has_no_chunks() {
        assert!(utf16_chunks("").is_empty());
    }

    #[test]
    fn text_is_split_after_twenty_units() {
        assert_eq!(chunk_lens(&"ư".repeat(20)), [20]);
        assert_eq!(chunk_lens(&"ư".repeat(21)), [20, 1]);
        assert_eq!(chunk_lens(&"ư".repeat(45)), [20, 20, 5]);
    }

    #[test]
    fn a_surrogate_pair_stays_in_one_chunk() {
        let text = format!("{}😀b", "a".repeat(19));
        assert_eq!(chunk_lens(&text), [19, 3]);
        assert_eq!(joined_chunks(&text), text);
    }

    #[test]
    fn chunks_join_back_to_the_text() {
        let text = "nghiêng nghiêng đường phố người Việt";
        assert_eq!(joined_chunks(text), text);
    }

    #[test]
    fn browsers_are_found_by_bundle_id() {
        for bundle_id in [
            "com.apple.Safari",
            "com.avast.browser",
            "com.google.Chrome",
            "com.google.Chrome.beta",
            "company.thebrowser.Browser",
        ] {
            assert!(is_browser(bundle_id), "{bundle_id}");
        }
        for bundle_id in ["com.apple.Notes", "com.apple.Terminal", ""] {
            assert!(!is_browser(bundle_id), "{bundle_id}");
        }
    }
}
