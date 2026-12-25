use objc2_core_graphics::CGEventFlags;

const SWITCH_MODIFIERS: CGEventFlags = CGEventFlags::MaskCommand.union(CGEventFlags::MaskShift);

pub const ALL_MODIFIERS: CGEventFlags = SWITCH_MODIFIERS
    .union(CGEventFlags::MaskControl)
    .union(CGEventFlags::MaskAlternate)
    .union(CGEventFlags::MaskSecondaryFn);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Chord {
    #[default]
    Released,
    OneDown,
    BothDown,
    Spent,
}

/// Tracks modifier changes to detect a standalone Command+Shift press and release for
/// switching input mode.
#[derive(Debug, Default)]
pub struct ModeSwitch {
    chord: Chord,
}

impl ModeSwitch {
    /// Updates the chord state from the current modifier flags. Returns `true` when a standalone
    /// Command+Shift chord is released and the input mode should switch.
    pub fn modifiers_changed(&mut self, flags: CGEventFlags) -> bool {
        let held = flags.intersection(ALL_MODIFIERS);
        let was_both_down = self.chord == Chord::BothDown;
        self.chord = next_chord(self.chord, held);

        let is_released = SWITCH_MODIFIERS.contains(held) && held != SWITCH_MODIFIERS;
        was_both_down && is_released
    }

    /// Marks any active modifier chord as spent so shortcuts or modified clicks do not switch mode
    /// when the modifiers are released.
    pub fn key_or_mouse_down(&mut self) {
        if self.chord != Chord::Released {
            self.chord = Chord::Spent;
        }
    }
}

fn next_chord(chord: Chord, held: CGEventFlags) -> Chord {
    if held.is_empty() {
        return Chord::Released;
    }
    if chord == Chord::Spent || !SWITCH_MODIFIERS.contains(held) {
        return Chord::Spent;
    }
    if held == SWITCH_MODIFIERS {
        return Chord::BothDown;
    }
    if chord == Chord::BothDown {
        return Chord::Spent;
    }
    Chord::OneDown
}

#[cfg(test)]
mod tests {
    use super::*;
    use Input::{Modifiers, Press};

    const NONE: CGEventFlags = CGEventFlags::empty();
    const COMMAND: CGEventFlags = CGEventFlags::MaskCommand;
    const SHIFT: CGEventFlags = CGEventFlags::MaskShift;
    const BOTH: CGEventFlags = SWITCH_MODIFIERS;
    const OPTION: CGEventFlags = CGEventFlags::MaskAlternate;
    const CAPS_LOCK: CGEventFlags = CGEventFlags::MaskAlphaShift;

    enum Input {
        Modifiers(CGEventFlags),
        Press,
    }

    fn switch_count(inputs: &[Input]) -> usize {
        let mut mode_switch = ModeSwitch::default();
        let mut count = 0;
        for input in inputs {
            match input {
                Modifiers(flags) => count += usize::from(mode_switch.modifiers_changed(*flags)),
                Press => mode_switch.key_or_mouse_down(),
            }
        }
        count
    }

    #[test]
    fn switches_once_in_any_press_and_release_order() {
        for first_down in [COMMAND, SHIFT] {
            for last_up in [COMMAND, SHIFT] {
                let inputs = [first_down, BOTH, last_up, NONE].map(Modifiers);
                assert_eq!(switch_count(&inputs), 1);
            }
        }
    }

    #[test]
    fn switches_when_both_change_in_one_event() {
        assert_eq!(switch_count(&[BOTH, NONE].map(Modifiers)), 1);
    }

    #[test]
    fn switches_on_the_first_release() {
        let inputs = [Modifiers(COMMAND), Modifiers(BOTH), Modifiers(SHIFT), Press];
        assert_eq!(switch_count(&inputs), 1);
    }

    #[test]
    fn one_modifier_alone_does_not_switch() {
        let inputs = [COMMAND, NONE, SHIFT, NONE].map(Modifiers);
        assert_eq!(switch_count(&inputs), 0);
    }

    #[test]
    fn a_press_while_both_are_down_cancels() {
        let inputs = [
            Modifiers(COMMAND),
            Modifiers(BOTH),
            Press,
            Modifiers(SHIFT),
            Modifiers(NONE),
        ];
        assert_eq!(switch_count(&inputs), 0);
    }

    #[test]
    fn a_press_before_the_second_modifier_cancels() {
        let inputs = [
            Modifiers(COMMAND),
            Press,
            Modifiers(BOTH),
            Modifiers(COMMAND),
            Modifiers(NONE),
        ];
        assert_eq!(switch_count(&inputs), 0);
    }

    #[test]
    fn another_modifier_cancels_until_all_are_released() {
        let inputs = [BOTH, BOTH | OPTION, BOTH, COMMAND, NONE].map(Modifiers);
        assert_eq!(switch_count(&inputs), 0);
    }

    #[test]
    fn tapping_shift_twice_while_holding_command_switches_once() {
        let inputs = [COMMAND, BOTH, COMMAND, BOTH, COMMAND, NONE].map(Modifiers);
        assert_eq!(switch_count(&inputs), 1);
    }

    #[test]
    fn typing_without_modifiers_does_not_block_the_next_switch() {
        let inputs = [Press, Press, Modifiers(BOTH), Modifiers(NONE)];
        assert_eq!(switch_count(&inputs), 1);
    }

    #[test]
    fn a_cancelled_chord_does_not_block_the_next_one() {
        let inputs = [
            Modifiers(BOTH),
            Press,
            Modifiers(NONE),
            Modifiers(BOTH),
            Modifiers(NONE),
        ];
        assert_eq!(switch_count(&inputs), 1);
    }

    #[test]
    fn caps_lock_does_not_cancel() {
        let inputs = [CAPS_LOCK, CAPS_LOCK | BOTH, CAPS_LOCK].map(Modifiers);
        assert_eq!(switch_count(&inputs), 1);
    }
}
