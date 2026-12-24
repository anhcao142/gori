use objc2_foundation::{ns_string, NSURL};

use crate::log;

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    fn AudioServicesCreateSystemSoundID(file: &NSURL, sound_id: *mut u32) -> i32;
    fn AudioServicesPlaySystemSound(sound_id: u32);
}

pub struct SwitchSound {
    id: u32,
}

impl SwitchSound {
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

    // The event tap holds the keyboard during this call. It takes under 2 ms, while NSSound took
    // 10 to 190 ms to start.
    pub fn play(&self) {
        unsafe { AudioServicesPlaySystemSound(self.id) };
    }
}
