use std::time::{Duration, Instant};

use objc2_core_graphics::CGEventFlags;

use crate::mode_switch::ALL_MODIFIERS;

const MAX_TAP: Duration = Duration::from_millis(300);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Released,
    Down(Instant),
    Spent,
}

#[derive(Debug, Default)]
pub struct OptionTap {
    state: State,
}

impl OptionTap {
    pub fn modifiers_changed(&mut self, flags: CGEventFlags, now: Instant) -> bool {
        let held = flags.intersection(ALL_MODIFIERS);
        let previous = self.state;
        self.state = next_state(previous, held, now);

        let State::Down(pressed_at) = previous else {
            return false;
        };
        held.is_empty() && now.duration_since(pressed_at) <= MAX_TAP
    }

    pub fn key_or_mouse_down(&mut self) {
        if self.state != State::Released {
            self.state = State::Spent;
        }
    }
}

fn next_state(state: State, held: CGEventFlags, now: Instant) -> State {
    if held.is_empty() {
        return State::Released;
    }
    if state == State::Released && held == CGEventFlags::MaskAlternate {
        return State::Down(now);
    }
    State::Spent
}

#[cfg(test)]
mod tests {
    use super::*;
    use Input::{Modifiers, Press, Wait};

    const NONE: CGEventFlags = CGEventFlags::empty();
    const OPTION: CGEventFlags = CGEventFlags::MaskAlternate;
    const SHIFT: CGEventFlags = CGEventFlags::MaskShift;
    const COMMAND: CGEventFlags = CGEventFlags::MaskCommand;
    const CONTROL: CGEventFlags = CGEventFlags::MaskControl;
    const FN: CGEventFlags = CGEventFlags::MaskSecondaryFn;
    const CAPS_LOCK: CGEventFlags = CGEventFlags::MaskAlphaShift;

    enum Input {
        Modifiers(CGEventFlags),
        Press,
        Wait(u64),
    }

    fn tap_count(inputs: &[Input]) -> usize {
        let mut option_tap = OptionTap::default();
        let mut now = Instant::now();
        let mut count = 0;
        for input in inputs {
            match input {
                Modifiers(flags) => count += usize::from(option_tap.modifiers_changed(*flags, now)),
                Press => option_tap.key_or_mouse_down(),
                Wait(millis) => now += Duration::from_millis(*millis),
            }
        }
        count
    }

    #[test]
    fn a_quick_press_and_release_is_a_tap() {
        let inputs = [Modifiers(OPTION), Wait(100), Modifiers(NONE)];
        assert_eq!(tap_count(&inputs), 1);
    }

    #[test]
    fn each_tap_counts() {
        let inputs = [OPTION, NONE, OPTION, NONE].map(Modifiers);
        assert_eq!(tap_count(&inputs), 2);
    }

    #[test]
    fn a_long_hold_is_not_a_tap() {
        let inputs = [Modifiers(OPTION), Wait(301), Modifiers(NONE)];
        assert_eq!(tap_count(&inputs), 0);
    }

    #[test]
    fn a_key_or_click_while_option_is_down_cancels() {
        let inputs = [Modifiers(OPTION), Press, Modifiers(NONE)];
        assert_eq!(tap_count(&inputs), 0);
    }

    #[test]
    fn another_modifier_cancels_until_all_are_released() {
        for other in [SHIFT, COMMAND, CONTROL, FN] {
            let option_first = [OPTION, OPTION | other, OPTION, NONE].map(Modifiers);
            assert_eq!(tap_count(&option_first), 0);
            let other_first = [other, OPTION | other, OPTION, NONE].map(Modifiers);
            assert_eq!(tap_count(&other_first), 0);
        }
    }

    #[test]
    fn a_cancelled_tap_does_not_block_the_next_one() {
        let inputs = [
            Modifiers(OPTION),
            Press,
            Modifiers(NONE),
            Press,
            Modifiers(OPTION),
            Modifiers(NONE),
        ];
        assert_eq!(tap_count(&inputs), 1);
    }

    #[test]
    fn a_tap_counts_while_caps_lock_is_on() {
        let inputs = [CAPS_LOCK, CAPS_LOCK | OPTION, CAPS_LOCK].map(Modifiers);
        assert_eq!(tap_count(&inputs), 1);
    }

    #[test]
    fn pressing_caps_lock_while_option_is_down_cancels() {
        let inputs = [OPTION, OPTION | CAPS_LOCK, CAPS_LOCK].map(Modifiers);
        assert_eq!(tap_count(&inputs), 0);
    }
}
