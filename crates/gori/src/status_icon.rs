use std::time::{Duration, Instant};

use crate::update::Stage;

/// The number of frames in one full turn of the loading animation.
pub const LOADING_FRAME_COUNT: usize = 8;

const SWITCH_TIME: Duration = Duration::from_millis(200);
const SWITCH_FRAME_TIME: Duration = Duration::from_millis(16);
const LOADING_FRAME_TIME: Duration = Duration::from_millis(100);
const UPDATED_TIME: Duration = Duration::from_secs(2);

/// What the menu bar should show at a given moment, including a single animation frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Icon {
    Title(&'static str),
    Switching { english_share: f64 },
    Loading { frame: usize },
    Updated,
}

/// Keeps track of mode switches and update progress to decide what the menu bar shows
/// and when it should change again.
pub struct StatusIcon {
    switch_ends_at: Instant,
    updated_ends_at: Instant,
    stage: Stage,
    stage_started_at: Instant,
}

impl StatusIcon {
    /// Sets up the menu bar icon for this launch. A restart after an update starts with
    /// a brief check mark.
    pub fn new(is_updated: bool, now: Instant) -> Self {
        let updated_time = if is_updated {
            UPDATED_TIME
        } else {
            Duration::ZERO
        };
        Self {
            switch_ends_at: now,
            updated_ends_at: now + updated_time,
            stage: Stage::Idle,
            stage_started_at: now,
        }
    }

    /// Starts the change between mode letters. A second switch reverses the motion
    /// from the letters' current positions.
    pub fn mode_switched(&mut self, now: Instant) {
        let time_left = self.switch_ends_at.saturating_duration_since(now);
        self.switch_ends_at = now + SWITCH_TIME - time_left;
    }

    /// Updates the icon for a change in update progress. A new check ends any check mark
    /// left from the previous update.
    pub fn stage_changed(&mut self, stage: Stage, now: Instant) {
        self.stage = stage;
        self.stage_started_at = now;
        self.updated_ends_at = now;
    }

    /// Returns whether the menu bar should show a warning. During a restart, the old tap
    /// is off on purpose, so only missing permission causes a warning.
    pub fn has_warning(&self, is_tap_on: bool, is_permitted: impl FnOnce() -> bool) -> bool {
        if self.stage == Stage::Restarting {
            return !is_permitted();
        }
        !is_tap_on
    }

    /// Returns the icon to show now. A warning takes priority over every animation,
    /// and the letter always follows the current typing mode.
    pub fn icon(&self, has_warning: bool, is_vietnamese: bool, now: Instant) -> Icon {
        if has_warning {
            return Icon::Title("!");
        }
        if matches!(
            self.stage,
            Stage::Checking | Stage::Installing | Stage::Restarting
        ) {
            let elapsed = now.saturating_duration_since(self.stage_started_at);
            let frame_count = elapsed.as_millis() / LOADING_FRAME_TIME.as_millis();
            return Icon::Loading {
                frame: frame_count as usize % LOADING_FRAME_COUNT,
            };
        }
        if now < self.updated_ends_at {
            return Icon::Updated;
        }
        if now < self.switch_ends_at {
            let old_letter_share = (self.switch_ends_at - now).div_duration_f64(SWITCH_TIME);
            let english_share = if is_vietnamese {
                old_letter_share
            } else {
                1.0 - old_letter_share
            };
            return Icon::Switching { english_share };
        }
        Icon::Title(if is_vietnamese { "V" } else { "E" })
    }

    /// Returns how long to wait before drawing the next frame.
    /// `None` means the icon stays still until something changes.
    pub fn time_to_next_frame(&self, icon: Icon, now: Instant) -> Option<Duration> {
        match icon {
            Icon::Title(_) => None,
            Icon::Switching { .. } => Some(SWITCH_FRAME_TIME),
            Icon::Loading { .. } => Some(LOADING_FRAME_TIME),
            Icon::Updated => Some(self.updated_ends_at.saturating_duration_since(now)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF_SWITCH: Duration = Duration::from_millis(100);
    const QUARTER_SWITCH: Duration = Duration::from_millis(50);

    fn assert_still(status_icon: &StatusIcon, is_vietnamese: bool, now: Instant, title: &str) {
        let icon = status_icon.icon(false, is_vietnamese, now);
        assert!(
            matches!(icon, Icon::Title(text) if text == title),
            "{icon:?}"
        );
        assert_eq!(status_icon.time_to_next_frame(icon, now), None);
    }

    fn english_share(status_icon: &StatusIcon, is_vietnamese: bool, now: Instant) -> f64 {
        match status_icon.icon(false, is_vietnamese, now) {
            Icon::Switching { english_share } => english_share,
            icon => panic!("{icon:?} is not a switch"),
        }
    }

    #[test]
    fn a_normal_launch_shows_the_letter_with_no_timer() {
        let start = Instant::now();
        let status_icon = StatusIcon::new(false, start);

        assert_still(&status_icon, true, start, "V");
        assert_still(&status_icon, false, start, "E");
    }

    #[test]
    fn a_warning_wins_over_every_animation_with_no_timer() {
        let start = Instant::now();
        for stage in [
            Stage::Idle,
            Stage::Checking,
            Stage::DialogOpen,
            Stage::Installing,
            Stage::Restarting,
        ] {
            for is_vietnamese in [true, false] {
                let mut status_icon = StatusIcon::new(true, start);
                status_icon.stage_changed(stage, start);
                status_icon.mode_switched(start);
                let now = start + HALF_SWITCH;

                let icon = status_icon.icon(true, is_vietnamese, now);

                assert_eq!(icon, Icon::Title("!"), "{stage:?}");
                assert_eq!(status_icon.time_to_next_frame(icon, now), None);
            }
        }
    }

    #[test]
    fn a_missing_tap_is_a_warning_except_during_the_restart() {
        let start = Instant::now();
        let mut status_icon = StatusIcon::new(false, start);
        for (stage, is_permitted, expected) in [
            (Stage::Installing, true, true),
            (Stage::Restarting, true, false),
            (Stage::Restarting, false, true),
            (Stage::Idle, true, true),
        ] {
            status_icon.stage_changed(stage, start);
            let result = status_icon.has_warning(false, || is_permitted);
            assert_eq!(result, expected, "{stage:?}, permitted {is_permitted}");
        }
        assert!(!status_icon.has_warning(true, || true));
    }

    #[test]
    fn a_switch_moves_to_the_new_letter_and_stops() {
        let start = Instant::now();
        for (is_vietnamese, shares, title) in [
            (false, [0.0, 0.25, 0.5], "E"),
            (true, [1.0, 0.75, 0.5], "V"),
        ] {
            let mut status_icon = StatusIcon::new(false, start);
            status_icon.mode_switched(start);

            for (now, share) in [start, start + QUARTER_SWITCH, start + HALF_SWITCH]
                .into_iter()
                .zip(shares)
            {
                assert_eq!(english_share(&status_icon, is_vietnamese, now), share);
                let icon = status_icon.icon(false, is_vietnamese, now);
                assert_eq!(
                    status_icon.time_to_next_frame(icon, now),
                    Some(SWITCH_FRAME_TIME)
                );
            }
            assert_still(&status_icon, is_vietnamese, start + SWITCH_TIME, title);
        }
    }

    #[test]
    fn a_second_switch_turns_back_from_where_the_letters_are() {
        let start = Instant::now();
        let mut status_icon = StatusIcon::new(false, start);
        status_icon.mode_switched(start);
        let second_switch = start + QUARTER_SWITCH;
        assert_eq!(english_share(&status_icon, false, second_switch), 0.25);

        status_icon.mode_switched(second_switch);

        assert_eq!(english_share(&status_icon, true, second_switch), 0.25);
        assert_still(&status_icon, true, second_switch + QUARTER_SWITCH, "V");
    }

    #[test]
    fn loading_runs_while_gori_checks_installs_and_restarts() {
        let start = Instant::now();
        for stage in [Stage::Checking, Stage::Installing, Stage::Restarting] {
            let mut status_icon = StatusIcon::new(false, start);
            status_icon.stage_changed(stage, start);

            for (milliseconds, frame) in [(0, 0), (99, 0), (100, 1), (750, 7), (800, 0)] {
                let now = start + Duration::from_millis(milliseconds);
                let icon = status_icon.icon(false, true, now);
                assert_eq!(icon, Icon::Loading { frame }, "{milliseconds} ms");
                assert_eq!(
                    status_icon.time_to_next_frame(icon, now),
                    Some(LOADING_FRAME_TIME)
                );
            }
        }
    }

    #[test]
    fn the_current_letter_returns_when_loading_ends() {
        let start = Instant::now();
        for stage in [Stage::DialogOpen, Stage::Idle] {
            let mut status_icon = StatusIcon::new(false, start);
            status_icon.stage_changed(Stage::Checking, start);
            status_icon.mode_switched(start);
            let now = start + SWITCH_TIME;

            status_icon.stage_changed(stage, now);

            assert_still(&status_icon, false, now, "E");
        }
    }

    #[test]
    fn a_switch_animates_while_a_dialog_is_open() {
        let start = Instant::now();
        let mut status_icon = StatusIcon::new(false, start);
        status_icon.stage_changed(Stage::DialogOpen, start);
        status_icon.mode_switched(start);

        assert_eq!(english_share(&status_icon, false, start + HALF_SWITCH), 0.5);
    }

    #[test]
    fn the_updated_sign_shows_once_after_an_update() {
        let start = Instant::now();
        let status_icon = StatusIcon::new(true, start);
        let now = start + Duration::from_millis(500);

        let icon = status_icon.icon(false, true, now);

        assert_eq!(icon, Icon::Updated);
        let time_left = status_icon.time_to_next_frame(icon, now).unwrap();
        assert_eq!(now + time_left, start + UPDATED_TIME);
        assert_still(&status_icon, true, start + UPDATED_TIME, "V");
    }

    #[test]
    fn a_new_check_ends_the_updated_sign() {
        let start = Instant::now();
        let mut status_icon = StatusIcon::new(true, start);
        status_icon.stage_changed(Stage::Checking, start);

        let icon = status_icon.icon(false, true, start);

        assert_eq!(icon, Icon::Loading { frame: 0 });
        for stage in [Stage::DialogOpen, Stage::Idle] {
            status_icon.stage_changed(stage, start + HALF_SWITCH);
            assert_still(&status_icon, true, start + HALF_SWITCH, "V");
        }
    }
}
