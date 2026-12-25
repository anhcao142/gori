use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::NonNull;
use std::time::Instant;

use gori_core::Engine;
use objc2_core_foundation::{
    kCFRunLoopCommonModes, CFMachPort, CFRetained, CFRunLoop, CFRunLoopSource,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventMask, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType,
};

use crate::controller::Controller;
use crate::key::{classify, Key};
use crate::mode_switch::ModeSwitch;
use crate::option_tap::OptionTap;
use crate::output::post_edit;
use crate::{log, secure_input};

// macOS sends the volume, brightness and other media keys as this event, not as `KeyDown`.
const SYSTEM_DEFINED: CGEventType = CGEventType(14);

const EVENTS_OF_INTEREST: CGEventMask = event_mask(CGEventType::KeyDown)
    | event_mask(SYSTEM_DEFINED)
    | event_mask(CGEventType::FlagsChanged)
    | event_mask(CGEventType::LeftMouseDown)
    | event_mask(CGEventType::RightMouseDown)
    | event_mask(CGEventType::OtherMouseDown);

const fn event_mask(event_type: CGEventType) -> CGEventMask {
    1 << event_type.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Pass,
    Swallow,
    ToggleMode,
}

/// Handles tap events by combining the typing engine, the mode switch detector, and the active
/// Vietnamese or English mode.
pub struct InputMethod {
    engine: Engine,
    mode_switch: ModeSwitch,
    option_tap: OptionTap,
    is_vietnamese: bool,
    key_count: usize,
}

impl InputMethod {
    pub fn new() -> Self {
        Self {
            engine: Engine::new(),
            mode_switch: ModeSwitch::default(),
            option_tap: OptionTap::default(),
            is_vietnamese: true,
            key_count: 0,
        }
    }

    pub fn is_vietnamese(&self) -> bool {
        self.is_vietnamese
    }

    pub fn toggle_mode(&mut self) {
        self.is_vietnamese = !self.is_vietnamese;
        self.engine.reset();
        let mode = if self.is_vietnamese { "V" } else { "E" };
        let key_count = std::mem::take(&mut self.key_count);
        log::write(&format!(
            "switched to {mode}, {key_count} key presses seen since the last switch"
        ));
    }

    fn reset_engine(&mut self) {
        self.engine.reset();
    }

    /// Clears both the typing engine and the mode switch state so missed key or modifier events
    /// cannot leave stale state behind.
    pub fn forget_input(&mut self) {
        self.engine = Engine::new();
        self.mode_switch = ModeSwitch::default();
        self.option_tap = OptionTap::default();
    }

    fn handle(
        &mut self,
        proxy: CGEventTapProxy,
        event_type: CGEventType,
        event: &CGEvent,
    ) -> Outcome {
        match event_type {
            CGEventType::KeyDown => self.key_down(proxy, event),
            CGEventType::FlagsChanged => self.flags_changed(proxy, event),
            SYSTEM_DEFINED => {
                self.cancel_modifier_shortcuts();
                Outcome::Pass
            }
            _ => self.mouse_down(proxy),
        }
    }

    fn flags_changed(&mut self, proxy: CGEventTapProxy, event: &CGEvent) -> Outcome {
        let flags = CGEvent::flags(Some(event));
        let is_switch = self.mode_switch.modifiers_changed(flags);
        let is_option_tap = self.option_tap.modifiers_changed(flags, Instant::now());
        // With secure input on, the tap gets the modifiers but not the key pressed with them, so
        // Command+Shift+S would look like Command+Shift alone.
        if secure_input::is_on() {
            if is_switch {
                log::write("Command+Shift ignored, secure input is on");
            }
            self.cancel_modifier_shortcuts();
            return Outcome::Pass;
        }
        if is_switch {
            self.leave_word(proxy);
            return Outcome::ToggleMode;
        }
        if is_option_tap && self.is_vietnamese {
            if let Some(edit) = self.engine.swap_last_word() {
                post_edit(proxy, &edit);
            }
        }
        Outcome::Pass
    }

    fn cancel_modifier_shortcuts(&mut self) {
        self.mode_switch.key_or_mouse_down();
        self.option_tap.key_or_mouse_down();
    }

    fn mouse_down(&mut self, proxy: CGEventTapProxy) -> Outcome {
        self.cancel_modifier_shortcuts();
        self.leave_word(proxy);
        Outcome::Pass
    }

    fn leave_word(&mut self, proxy: CGEventTapProxy) {
        let edit = self.engine.separator('\n');
        self.engine.reset();
        if secure_input::is_on() {
            return;
        }
        if let Some(edit) = edit {
            post_edit(proxy, &edit);
        }
    }

    fn key_down(&mut self, proxy: CGEventTapProxy, event: &CGEvent) -> Outcome {
        self.cancel_modifier_shortcuts();
        self.key_count += 1;
        if !self.is_vietnamese {
            return Outcome::Pass;
        }

        let key = read_key(event);
        if key == Key::SwapLastWord && is_autorepeat(event) {
            return Outcome::Swallow;
        }
        let edit = match key {
            Key::Letter(letter) => self.engine.letter(letter),
            Key::Separator(separator) => self.engine.separator(separator),
            Key::SwapLastWord => self.engine.swap_last_word(),
            Key::Backspace => {
                self.engine.backspace();
                None
            }
            Key::Reset => {
                self.leave_word(proxy);
                None
            }
        };

        let Some(edit) = edit else {
            return outcome_without_edit(key);
        };
        post_edit(proxy, &edit);
        if matches!(key, Key::Separator(_)) {
            // Posted events enter the stream before the event that the callback returns.
            return Outcome::Pass;
        }
        Outcome::Swallow
    }
}

/// Swallows Option+Z even with no edit so macOS does not insert its Option-layer character.
fn outcome_without_edit(key: Key) -> Outcome {
    if key == Key::SwapLastWord {
        return Outcome::Swallow;
    }
    Outcome::Pass
}

fn is_autorepeat(event: &CGEvent) -> bool {
    CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventAutorepeat) != 0
}

fn read_key(event: &CGEvent) -> Key {
    let keycode = CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventKeycode);
    let mut units = [0; 4];
    let mut unit_count = 0;
    unsafe {
        CGEvent::keyboard_get_unicode_string(
            Some(event),
            units.len() as _,
            &mut unit_count,
            units.as_mut_ptr(),
        );
    }
    let text = &units[..units.len().min(unit_count as usize)];
    classify(keycode, CGEvent::flags(Some(event)), text)
}

/// Holds an active macOS session event tap attached to the main run loop to intercept keyboard
/// and mouse events.
pub struct Tap {
    port: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
}

impl Tap {
    /// Creates a session event tap attached to the main run loop and delivers events to
    /// `controller`. Returns `None` if macOS cannot create or schedule the tap. `controller` must
    /// remain alive at the same address until `stop` is called.
    pub fn start(controller: &Controller) -> Option<Self> {
        let user_info = std::ptr::from_ref(controller).cast_mut().cast();
        let port = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                EVENTS_OF_INTEREST,
                Some(on_event),
                user_info,
            )
        }?;
        let source = CFMachPort::new_run_loop_source(None, Some(&port), 0)?;
        CFRunLoop::main()?.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
        Some(Self { port, source })
    }

    pub fn is_enabled(&self) -> bool {
        CGEvent::tap_is_enabled(&self.port)
    }

    pub fn enable(&self) {
        CGEvent::tap_enable(&self.port, true);
    }

    pub fn stop(self) {
        CGEvent::tap_enable(&self.port, false);
        if let Some(run_loop) = CFRunLoop::main() {
            run_loop.remove_source(Some(&self.source), unsafe { kCFRunLoopCommonModes });
        }
        self.port.invalidate();
    }
}

unsafe extern "C-unwind" fn on_event(
    proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    let controller = unsafe { &*user_info.cast::<Controller>() };
    let handled = catch_unwind(AssertUnwindSafe(|| {
        handle_event(controller, proxy, event_type, event)
    }));
    match handled {
        Ok(Outcome::Swallow) => std::ptr::null_mut(),
        Ok(_) => event.as_ptr(),
        Err(_) => {
            controller.input_method().borrow_mut().forget_input();
            event.as_ptr()
        }
    }
}

fn handle_event(
    controller: &Controller,
    proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: NonNull<CGEvent>,
) -> Outcome {
    let disabled_by = match event_type {
        CGEventType::TapDisabledByTimeout => Some("timeout"),
        CGEventType::TapDisabledByUserInput => Some("user input"),
        _ => None,
    };
    if let Some(reason) = disabled_by {
        log::write(&format!("macOS turned the event tap off: {reason}"));
        controller.tap_disabled();
        return Outcome::Pass;
    }

    if controller.take_focus_change() {
        controller.input_method().borrow_mut().reset_engine();
    }
    let event = unsafe { event.as_ref() };
    let outcome = controller
        .input_method()
        .borrow_mut()
        .handle(proxy, event_type, event);
    if outcome == Outcome::ToggleMode {
        controller.toggle_mode();
    }
    outcome
}
