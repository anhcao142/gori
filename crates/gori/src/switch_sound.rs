use objc2_foundation::{ns_string, NSURL};

use crate::log;

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    fn AudioServicesCreateSystemSoundID(file: &NSURL, sound_id: *mut u32) -> i32;
    fn AudioServicesPlaySystemSound(sound_id: u32);
}

/// Holds the loaded macOS Tink sound used when the input mode switches.
pub struct SwitchSound {
    id: u32,
}

impl SwitchSound {
    /// Loads the macOS Tink sound for playback. Returns `None` when macOS cannot load the file, so
    /// switching continues without sound.
    pub fn load() -> Option<Self> {
        let file = NSURL::fileURLWithPath(ns_string!("/System/Library/Sounds/Tink.aiff"));
        let mut id = 0;
        let status = unsafe { AudioServicesCreateSystemSoundID(&file, &mut id) };
        if status != 0 {
            log::write(&format!("the switch sound did not load: {status}"));
            return None;
        }
        Some(Self { id })
    }

    /// Starts the switch sound without waiting for playback to finish.
    pub fn play(&self) {
        // `AudioServicesPlaySystemSound` sends playback to the system sound server and returns
        // right away. Higher-level players like `NSSound` do more work on the calling thread while
        // the event tap holds the keyboard.
        unsafe { AudioServicesPlaySystemSound(self.id) };
    }
}
