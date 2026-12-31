use std::f64::consts::PI;
use std::time::{Duration, Instant};

use crate::update::Stage;

const SWITCH_TIME: Duration = Duration::from_millis(300);
const SWITCH_FRAME_TIME: Duration = Duration::from_millis(16);
const BAR_SLIDE_TIME: Duration = Duration::from_millis(700);
const BAR_FRAME_TIME: Duration = Duration::from_millis(33);
const UPDATED_TIME: Duration = Duration::from_secs(2);

/// What the menu bar should show at a given moment, including a single animation frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Icon {
    Warning,
    Letter {
        english_share: f64,
        bar_position: Option<f64>,
    },
    Updated,
}

impl Icon {
    /// Returns the icon's accessibility description and the text to show when there is no image.
    /// During a switch, the text follows the shape of the letter.
    pub fn text(self) -> &'static str {
        match self {
            Self::Warning => "!",
            Self::Letter { english_share, .. } if english_share < 0.5 => "V",
            Self::Letter { .. } => "E",
            Self::Updated => "✓",
        }
    }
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

    /// Starts the change between mode letters. A second switch turns back
    /// from the current shape.
    pub fn mode_switched(&mut self, now: Instant) {
        let new_letter_share = 1.0 - self.old_letter_share(now);
        self.switch_ends_at = now + SWITCH_TIME.mul_f64(new_letter_share.cbrt());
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

    /// Returns the icon to show now. A warning takes priority over everything else.
    /// The mode letter can change shape while the update bar moves below it.
    pub fn icon(&self, has_warning: bool, is_vietnamese: bool, now: Instant) -> Icon {
        if has_warning {
            return Icon::Warning;
        }
        if now < self.updated_ends_at {
            return Icon::Updated;
        }
        let old_letter_share = self.old_letter_share(now);
        let english_share = if is_vietnamese {
            old_letter_share
        } else {
            1.0 - old_letter_share
        };
        Icon::Letter {
            english_share,
            bar_position: self.bar_position(now),
        }
    }

    fn old_letter_share(&self, now: Instant) -> f64 {
        let time_left = self.switch_ends_at.saturating_duration_since(now);
        time_left.div_duration_f64(SWITCH_TIME).powi(3)
    }

    fn bar_position(&self, now: Instant) -> Option<f64> {
        if matches!(self.stage, Stage::Idle | Stage::DialogOpen) {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.stage_started_at);
        let slide_count = elapsed.div_duration_f64(BAR_SLIDE_TIME);
        Some((1.0 - (PI * slide_count).cos()) / 2.0)
    }

    /// Returns how long to wait before drawing the next frame.
    /// `None` means the icon stays still until something changes.
    /// Use the same time you used to get the icon.
    pub fn time_to_next_frame(&self, icon: Icon, now: Instant) -> Option<Duration> {
        match icon {
            Icon::Updated => Some(self.updated_ends_at.saturating_duration_since(now)),
            Icon::Letter { .. } if now < self.switch_ends_at => Some(SWITCH_FRAME_TIME),
            Icon::Letter {
                bar_position: Some(_),
                ..
            } => Some(BAR_FRAME_TIME),
            Icon::Warning | Icon::Letter { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF_SWITCH: Duration = Duration::from_millis(150);

    fn letter(status_icon: &StatusIcon, is_vietnamese: bool, now: Instant) -> (f64, Option<f64>) {
        match status_icon.icon(false, is_vietnamese, now) {
            Icon::Letter {
                english_share,
                bar_position,
            } => (english_share, bar_position),
            icon => panic!("{icon:?} is not a letter"),
        }
    }

    fn assert_still(status_icon: &StatusIcon, is_vietnamese: bool, now: Instant) {
        let icon = status_icon.icon(false, is_vietnamese, now);
        let expected = Icon::Letter {
            english_share: if is_vietnamese { 0.0 } else { 1.0 },
            bar_position: None,
        };
        assert_eq!(icon, expected);
        assert_eq!(status_icon.time_to_next_frame(icon, now), None);
    }

    fn assert_close(value: f64, expected: f64) {
        assert!((value - expected).abs() < 1e-6, "{value} is not {expected}");
    }

    #[test]
    fn the_text_of_an_icon_matches_what_it_shows() {
        let letter = |english_share| Icon::Letter {
            english_share,
            bar_position: Some(0.5),
        };
        for (icon, text) in [
            (Icon::Warning, "!"),
            (Icon::Updated, "✓"),
            (letter(0.0), "V"),
            (letter(0.4), "V"),
            (letter(0.6), "E"),
            (letter(1.0), "E"),
        ] {
            assert_eq!(icon.text(), text, "{icon:?}");
        }
    }

    #[test]
    fn a_normal_launch_shows_the_letter_with_no_timer() {
        let start = Instant::now();
        let status_icon = StatusIcon::new(false, start);

        assert_still(&status_icon, true, start);
        assert_still(&status_icon, false, start);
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

                assert_eq!(icon, Icon::Warning, "{stage:?}");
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
    fn a_switch_slows_down_into_the_new_letter_and_stops() {
        let start = Instant::now();
        for (is_vietnamese, shares) in [(false, [0.0, 0.875]), (true, [1.0, 0.125])] {
            let mut status_icon = StatusIcon::new(false, start);
            status_icon.mode_switched(start);

            for (now, share) in [start, start + HALF_SWITCH].into_iter().zip(shares) {
                assert_close(letter(&status_icon, is_vietnamese, now).0, share);
                let icon = status_icon.icon(false, is_vietnamese, now);
                assert_eq!(
                    status_icon.time_to_next_frame(icon, now),
                    Some(SWITCH_FRAME_TIME)
                );
            }
            assert_still(&status_icon, is_vietnamese, start + SWITCH_TIME);
        }
    }

    #[test]
    fn a_second_switch_turns_back_from_the_current_shape() {
        let start = Instant::now();
        for milliseconds in [0, 20, 100, 150, 280, 300] {
            let mut status_icon = StatusIcon::new(false, start);
            status_icon.mode_switched(start);
            let second_switch = start + Duration::from_millis(milliseconds);
            let (share, _) = letter(&status_icon, false, second_switch);

            status_icon.mode_switched(second_switch);

            assert_close(letter(&status_icon, true, second_switch).0, share);
            let later = second_switch + Duration::from_millis(16);
            assert!(letter(&status_icon, true, later).0 <= share);
            assert_still(&status_icon, true, second_switch + SWITCH_TIME);
        }
    }

    #[test]
    fn the_bar_slides_under_the_letter_while_gori_checks_installs_and_restarts() {
        let start = Instant::now();
        for stage in [Stage::Checking, Stage::Installing, Stage::Restarting] {
            for (is_vietnamese, share) in [(true, 0.0), (false, 1.0)] {
                let mut status_icon = StatusIcon::new(false, start);
                status_icon.stage_changed(stage, start);

                for (milliseconds, expected) in
                    [(0, 0.0), (350, 0.5), (700, 1.0), (1050, 0.5), (1400, 0.0)]
                {
                    let now = start + Duration::from_millis(milliseconds);
                    let (english_share, bar_position) = letter(&status_icon, is_vietnamese, now);
                    assert_eq!(english_share, share);
                    assert_close(bar_position.unwrap(), expected);
                    let icon = status_icon.icon(false, is_vietnamese, now);
                    assert_eq!(
                        status_icon.time_to_next_frame(icon, now),
                        Some(BAR_FRAME_TIME)
                    );
                }
            }
        }
    }

    #[test]
    fn a_switch_shows_above_the_bar_and_the_bar_goes_on() {
        let start = Instant::now();
        let mut status_icon = StatusIcon::new(false, start);
        status_icon.stage_changed(Stage::Checking, start);
        let switch = start + Duration::from_millis(200);
        let now = switch + HALF_SWITCH;
        let (_, position_without_switch) = letter(&status_icon, true, now);

        status_icon.mode_switched(switch);

        let (english_share, bar_position) = letter(&status_icon, false, now);
        assert_close(english_share, 0.875);
        assert_eq!(bar_position, position_without_switch);
        let icon = status_icon.icon(false, false, now);
        assert_eq!(
            status_icon.time_to_next_frame(icon, now),
            Some(SWITCH_FRAME_TIME)
        );
    }

    #[test]
    fn the_current_letter_stays_when_loading_ends() {
        let start = Instant::now();
        for stage in [Stage::DialogOpen, Stage::Idle] {
            let mut status_icon = StatusIcon::new(false, start);
            status_icon.stage_changed(Stage::Checking, start);
            status_icon.mode_switched(start);
            let now = start + SWITCH_TIME;

            status_icon.stage_changed(stage, now);

            assert_still(&status_icon, false, now);
        }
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
        assert_still(&status_icon, true, start + UPDATED_TIME);
    }

    #[test]
    fn a_new_check_ends_the_updated_sign() {
        let start = Instant::now();
        let mut status_icon = StatusIcon::new(true, start);
        status_icon.stage_changed(Stage::Checking, start);

        assert_eq!(letter(&status_icon, true, start), (0.0, Some(0.0)));
        for stage in [Stage::DialogOpen, Stage::Idle] {
            status_icon.stage_changed(stage, start + HALF_SWITCH);
            assert_still(&status_icon, true, start + HALF_SWITCH);
        }
    }
}
