use objc2_core_graphics::CGEventFlags;

const RETURN_KEYCODE: i64 = 0x24;
const TAB_KEYCODE: i64 = 0x30;
const BACKSPACE_KEYCODE: i64 = 0x33;
const KEYPAD_ENTER_KEYCODE: i64 = 0x4C;
const Z_KEYCODE: i64 = 0x06;

const SHORTCUT_MODIFIERS: CGEventFlags = CGEventFlags::MaskCommand
    .union(CGEventFlags::MaskControl)
    .union(CGEventFlags::MaskAlternate)
    .union(CGEventFlags::MaskSecondaryFn);

/// A classified key-down event expressed as the action the typing engine handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Letter(char),
    Separator(char),
    Backspace,
    SwapLastWord,
    Reset,
}

/// Classifies a macOS key-down event from its keycode, modifier flags, and UTF-16 text into
/// the corresponding `Key` action.
pub fn classify(keycode: i64, flags: CGEventFlags, text: &[u16]) -> Key {
    if flags.intersects(SHORTCUT_MODIFIERS) {
        return classify_shortcut(keycode, flags);
    }
    match keycode {
        BACKSPACE_KEYCODE => Key::Backspace,
        RETURN_KEYCODE | KEYPAD_ENTER_KEYCODE => Key::Separator('\n'),
        TAB_KEYCODE => Key::Separator('\t'),
        _ => classify_text(text),
    }
}

fn classify_shortcut(keycode: i64, flags: CGEventFlags) -> Key {
    // Holding Option changes the character produced by Z, so match the keycode instead of text.
    let held = flags.intersection(SHORTCUT_MODIFIERS.union(CGEventFlags::MaskShift));
    if keycode == Z_KEYCODE && held == CGEventFlags::MaskAlternate {
        return Key::SwapLastWord;
    }
    Key::Reset
}

fn classify_text(text: &[u16]) -> Key {
    let &[unit] = text else {
        return Key::Reset;
    };
    match char::from_u32(unit.into()) {
        Some(letter) if letter.is_ascii_alphabetic() => Key::Letter(letter),
        Some(separator @ ' '..='~') => Key::Separator(separator),
        _ => Key::Reset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A_KEYCODE: i64 = 0x00;
    const NO_FLAGS: CGEventFlags = CGEventFlags::empty();

    fn classify_typed(text: &str) -> Key {
        let units: Vec<u16> = text.encode_utf16().collect();
        classify(A_KEYCODE, NO_FLAGS, &units)
    }

    #[test]
    fn ascii_letters_keep_their_case() {
        assert_eq!(classify_typed("a"), Key::Letter('a'));
        assert_eq!(classify_typed("W"), Key::Letter('W'));
    }

    #[test]
    fn shift_and_caps_lock_are_not_shortcuts() {
        let flags = CGEventFlags::MaskShift | CGEventFlags::MaskAlphaShift;
        assert_eq!(classify(A_KEYCODE, flags, &[0x41]), Key::Letter('A'));
    }

    #[test]
    fn space_digits_and_punctuation_are_separators() {
        for separator in [' ', '0', '9', '.', ',', '/', '@', '[', '`', '~'] {
            let key = classify_typed(&separator.to_string());
            assert_eq!(key, Key::Separator(separator));
        }
    }

    #[test]
    fn return_enter_and_tab_are_separators() {
        assert_eq!(classify(0x24, NO_FLAGS, &[0x0D]), Key::Separator('\n'));
        assert_eq!(classify(0x4C, NO_FLAGS, &[0x03]), Key::Separator('\n'));
        assert_eq!(classify(0x30, NO_FLAGS, &[0x09]), Key::Separator('\t'));
    }

    #[test]
    fn delete_is_backspace_but_forward_delete_is_a_reset() {
        assert_eq!(classify(0x33, NO_FLAGS, &[0x08]), Key::Backspace);
        assert_eq!(classify(0x75, NO_FLAGS, &[0x7F]), Key::Reset);
    }

    #[test]
    fn cursor_and_escape_keys_are_resets() {
        let left_arrow = classify(0x7B, CGEventFlags::MaskSecondaryFn, &[0x1C]);
        let home = classify(0x73, CGEventFlags::MaskSecondaryFn, &[0x01]);
        let escape = classify(0x35, NO_FLAGS, &[0x1B]);
        assert_eq!([left_arrow, home, escape], [Key::Reset; 3]);
    }

    #[test]
    fn no_text_long_text_and_other_letters_are_resets() {
        for text in ["", "ab", "é", "ư", "ы", "\u{F702}", "😀"] {
            assert_eq!(classify_typed(text), Key::Reset, "{text:?}");
        }
    }

    #[test]
    fn keys_with_a_shortcut_modifier_are_resets() {
        for flags in [
            CGEventFlags::MaskCommand,
            CGEventFlags::MaskControl,
            CGEventFlags::MaskAlternate,
            CGEventFlags::MaskSecondaryFn,
        ] {
            assert_eq!(classify(A_KEYCODE, flags, &[0x61]), Key::Reset);
            assert_eq!(classify(0x33, flags, &[0x08]), Key::Reset);
        }
    }

    #[test]
    fn only_option_z_swaps() {
        let option = CGEventFlags::MaskAlternate;
        let with_caps_lock = option | CGEventFlags::MaskAlphaShift;
        for flags in [option, with_caps_lock] {
            assert_eq!(classify(0x06, flags, &[0x03A9]), Key::SwapLastWord);
        }

        for extra in [
            CGEventFlags::MaskCommand,
            CGEventFlags::MaskControl,
            CGEventFlags::MaskShift,
            CGEventFlags::MaskSecondaryFn,
        ] {
            assert_eq!(classify(0x06, option | extra, &[0x7A]), Key::Reset);
        }
    }
}
