use std::cell::{Cell, RefCell};
use std::thread::{self, JoinHandle};

use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationDelegate, NSBaselineOffsetAttributeName, NSControlStateValue,
    NSControlStateValueOff, NSControlStateValueOn, NSFont, NSFontAttributeName, NSFontWeightMedium,
    NSMenu, NSMenuDelegate, NSMenuItem, NSRunningApplication, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength, NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidActivateApplicationNotification,
};
use objc2_application_services::{
    kAXTrustedCheckOptionPrompt, AXIsProcessTrusted, AXIsProcessTrustedWithOptions,
};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_foundation::{
    ns_string, NSAttributedString, NSDictionary, NSNotification, NSNumber, NSRunLoop,
    NSRunLoopCommonModes, NSString, NSTimer,
};

use crate::switch_sound::SwitchSound;
use crate::tap::{InputMethod, Tap};
use crate::{alert, log, login_item, secure_input, update};

const CHECK_SECONDS: f64 = 1.0;
const CHECK_SECONDS_WITH_TAP_ON: f64 = 10.0;
const STATUS_FONT_SIZE: f64 = 17.0;
const STATUS_BASELINE_OFFSET: f64 = -1.5;
const POST_EVENT_REQUEST: u32 = 0;
const ACCESS_GRANTED: u32 = 0;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOHIDCheckAccess(request_type: u32) -> u32;
}

pub struct Ivars {
    input_method: RefCell<InputMethod>,
    tap: RefCell<Option<Tap>>,
    has_focus_changed: Cell<bool>,
    was_openkey_running: Cell<bool>,
    was_secure_input_on: Cell<bool>,
    tap_state: Cell<&'static str>,
    check_timer: RefCell<Option<Retained<NSTimer>>>,
    update_thread: RefCell<Option<JoinHandle<()>>>,
    switch_sound: Option<SwitchSound>,
    status_item: Retained<NSStatusItem>,
    update_item: Retained<NSMenuItem>,
    mode_item: Retained<NSMenuItem>,
    login_item: Retained<NSMenuItem>,
}

define_class!(
    /// Coordinates the menu bar UI, Accessibility permission checks, focus tracking, OpenKey
    /// conflict warnings, and the keyboard event tap on the main thread.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GoriController"]
    #[ivars = Ivars]
    pub struct Controller;

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn application_did_finish_launching(&self, _notification: &NSNotification) {
            self.show_mode();
            request_permission();
            self.follow_system();
            self.observe_focus();
        }
    }

    unsafe impl NSMenuDelegate for Controller {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, _menu: &NSMenu) {
            let ivars = self.ivars();
            let is_vietnamese = ivars.input_method.borrow().is_vietnamese();
            ivars.mode_item.setState(checkmark(is_vietnamese));
            ivars.login_item.setState(checkmark(login_item::is_enabled()));
        }
    }

    impl Controller {
        #[unsafe(method(updateItemClicked:))]
        fn update_item_clicked(&self, _sender: &AnyObject) {
            let mut update_thread = self.ivars().update_thread.borrow_mut();
            let is_running = update_thread
                .as_ref()
                .is_some_and(|thread| !thread.is_finished());
            if !is_running {
                *update_thread = Some(thread::spawn(update::run_with_alerts));
            }
        }

        #[unsafe(method(modeItemClicked:))]
        fn mode_item_clicked(&self, _sender: &AnyObject) {
            self.toggle_mode();
        }

        #[unsafe(method(loginItemClicked:))]
        fn login_item_clicked(&self, _sender: &AnyObject) {
            if let Err(error) = login_item::toggle() {
                let reason = error.localizedDescription().to_string();
                thread::spawn(move || alert::show("Could not change Start at Login", &reason));
            }
        }

        #[unsafe(method(focusChanged:))]
        fn focus_changed(&self, _notification: &NSNotification) {
            self.ivars().has_focus_changed.set(true);
            self.follow_system();
        }

        #[unsafe(method(runChecks:))]
        fn run_checks(&self, _timer: &NSTimer) {
            self.follow_system();
        }
    }
);

impl Controller {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let status_bar = NSStatusBar::systemStatusBar();
        let this = Self::alloc(mtm).set_ivars(Ivars {
            input_method: RefCell::new(InputMethod::new()),
            tap: RefCell::new(None),
            has_focus_changed: Cell::new(false),
            was_openkey_running: Cell::new(false),
            was_secure_input_on: Cell::new(false),
            tap_state: Cell::new(""),
            check_timer: RefCell::new(None),
            update_thread: RefCell::new(None),
            switch_sound: SwitchSound::load(),
            status_item: status_bar.statusItemWithLength(NSVariableStatusItemLength),
            update_item: menu_item(
                mtm,
                ns_string!("Check for Updates…"),
                sel!(updateItemClicked:),
            ),
            mode_item: menu_item(mtm, ns_string!("Type Vietnamese"), sel!(modeItemClicked:)),
            login_item: menu_item(mtm, ns_string!("Start at Login"), sel!(loginItemClicked:)),
        });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.attach_menu();
        this
    }

    pub fn input_method(&self) -> &RefCell<InputMethod> {
        &self.ivars().input_method
    }

    pub fn toggle_mode(&self) {
        self.input_method().borrow_mut().toggle_mode();
        if let Some(sound) = &self.ivars().switch_sound {
            sound.play();
        }
        self.show_mode();
    }

    /// Reports whether the active app or Space changed since the last check and clears the flag.
    pub fn take_focus_change(&self) -> bool {
        self.ivars().has_focus_changed.take()
    }

    /// Handles macOS disabling the event tap, discarding in-progress input and re-enabling the
    /// tap if Accessibility permission is still granted.
    pub fn tap_disabled(&self) {
        self.input_method().borrow_mut().forget_input();
        // When permission is gone, leave the tap disabled instead of tearing it down inside its
        // own callback so the next permission check can remove it.
        if is_permitted() {
            self.enable_tap();
        }
        self.show_mode();
        self.schedule_next_checks();
    }

    fn enable_tap(&self) {
        if let Some(tap) = self.ivars().tap.borrow().as_ref() {
            tap.enable();
        }
    }

    fn attach_menu(&self) {
        let mtm = self.mtm();
        let ivars = self.ivars();
        let quit_item = menu_item(mtm, ns_string!("Quit Gori"), sel!(terminate:));
        unsafe {
            ivars.update_item.setTarget(Some(self));
            ivars.mode_item.setTarget(Some(self));
            ivars.login_item.setTarget(Some(self));
            quit_item.setTarget(Some(&NSApplication::sharedApplication(mtm)));
        }

        let version_item = NSMenuItem::new(mtm);
        version_item.setTitle(ns_string!(concat!("Gori ", env!("CARGO_PKG_VERSION"))));
        version_item.setEnabled(false);

        let menu = NSMenu::new(mtm);
        menu.addItem(&version_item);
        menu.addItem(&ivars.update_item);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&ivars.mode_item);
        menu.addItem(&ivars.login_item);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&quit_item);
        menu.setDelegate(Some(ProtocolObject::from_ref(self)));
        ivars.status_item.setMenu(Some(&menu));
    }

    fn follow_system(&self) {
        // AppKit drains its own pool only when the app gets an event, which is rare here.
        autoreleasepool(|_| {
            self.follow_permission(is_permitted());
            self.follow_openkey();
            self.follow_secure_input();
            self.schedule_next_checks();
        });
    }

    fn follow_permission(&self, is_permitted: bool) {
        if is_permitted {
            self.enable_tap();
        }
        self.log_tap_state(is_permitted);
        let is_settled = if is_permitted {
            self.is_tap_on()
        } else {
            self.ivars().tap.borrow().is_none()
        };
        if is_settled {
            self.show_mode();
            return;
        }
        // A tap that macOS does not turn on again is replaced, so Gori need not be restarted.
        self.stop_tap();
        if is_permitted {
            self.ivars().tap.replace(Tap::start(self));
        }
        self.log_tap_state(is_permitted);
        self.show_mode();
    }

    fn is_tap_on(&self) -> bool {
        let tap = self.ivars().tap.borrow();
        tap.as_ref().is_some_and(Tap::is_enabled)
    }

    fn log_tap_state(&self, is_permitted: bool) {
        let state = match (is_permitted, self.is_tap_on()) {
            (true, true) => "event tap on",
            (true, false) => "event tap off, starting a new one",
            (false, _) => "permission missing, no event tap",
        };
        if self.ivars().tap_state.replace(state) != state {
            log::write(state);
        }
    }

    fn follow_secure_input(&self) {
        let is_on = secure_input::is_on();
        if self.ivars().was_secure_input_on.replace(is_on) == is_on {
            return;
        }
        if is_on {
            let front_app = secure_input::front_app_name();
            log::write(&format!("secure input on, app in front: {front_app}"));
        } else {
            log::write("secure input off");
        }
    }

    fn stop_tap(&self) {
        if let Some(tap) = self.ivars().tap.take() {
            tap.stop();
        }
        self.input_method().borrow_mut().forget_input();
    }

    fn observe_focus(&self) {
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        unsafe {
            for name in [
                NSWorkspaceDidActivateApplicationNotification,
                NSWorkspaceActiveSpaceDidChangeNotification,
            ] {
                center.addObserver_selector_name_object(
                    self,
                    sel!(focusChanged:),
                    Some(name),
                    None,
                );
            }
        }
    }

    fn schedule_next_checks(&self) {
        let seconds = if self.is_tap_on() {
            CHECK_SECONDS_WITH_TAP_ON
        } else {
            CHECK_SECONDS
        };
        unsafe {
            let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                seconds,
                self,
                sel!(runChecks:),
                None,
                false,
            );
            timer.setTolerance(seconds / 2.0);
            NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            if let Some(old_timer) = self.ivars().check_timer.replace(Some(timer)) {
                old_timer.invalidate();
            }
        }
    }

    fn show_mode(&self) {
        let Some(button) = self.ivars().status_item.button(self.mtm()) else {
            return;
        };
        let title = self.status_title();
        // AppKit redraws the menu bar item on every set, also when the text is the same.
        if *button.title() != *title {
            button.setAttributedTitle(&status_text(title));
        }
    }

    fn status_title(&self) -> &'static NSString {
        if !self.is_tap_on() {
            return ns_string!("!");
        }
        if self.input_method().borrow().is_vietnamese() {
            return ns_string!("V");
        }
        ns_string!("E")
    }

    /// macOS posts no launch notification for a menu bar app such as OpenKey.
    fn follow_openkey(&self) {
        let is_running = is_openkey_running();
        let was_running = self.ivars().was_openkey_running.replace(is_running);
        if is_running && !was_running {
            thread::spawn(|| {
                alert::show(
                    "OpenKey is running",
                    "Gori and OpenKey would both edit what you type. Please quit OpenKey.",
                );
            });
        }
    }
}

/// Makes the menu bar letter about as tall as the icons next to it. It has no color of its own, so
/// macOS keeps it readable on light and dark menu bars.
fn status_text(title: &NSString) -> Retained<NSAttributedString> {
    let font = NSFont::systemFontOfSize_weight(STATUS_FONT_SIZE, unsafe { NSFontWeightMedium });
    let offset = NSNumber::new_f64(STATUS_BASELINE_OFFSET);
    let attributes = NSDictionary::<NSString, AnyObject>::from_slices(
        &[unsafe { NSFontAttributeName }, unsafe {
            NSBaselineOffsetAttributeName
        }],
        &[font.as_ref(), offset.as_ref()],
    );
    unsafe { NSAttributedString::new_with_attributes(title, &attributes) }
}

fn is_openkey_running() -> bool {
    let bundle_id = ns_string!("com.tuyenmai.openkey");
    !NSRunningApplication::runningApplicationsWithBundleIdentifier(bundle_id).is_empty()
}

/// Since macOS 27.3 an app allowed to control only chosen apps also counts as trusted, but it
/// cannot post keys.
fn is_permitted() -> bool {
    let is_trusted = unsafe { AXIsProcessTrusted() };
    // `CGPreflightPostEventAccess` keeps its first answer once an event tap exists.
    is_trusted && unsafe { IOHIDCheckAccess(POST_EVENT_REQUEST) } == ACCESS_GRANTED
}

fn request_permission() {
    let options = CFDictionary::from_slices(
        &[unsafe { kAXTrustedCheckOptionPrompt }],
        &[CFBoolean::new(true)],
    );
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
}

fn menu_item(mtm: MainThreadMarker, title: &NSString, action: Sel) -> Retained<NSMenuItem> {
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            title,
            Some(action),
            ns_string!(""),
        )
    }
}

fn checkmark(is_checked: bool) -> NSControlStateValue {
    if is_checked {
        return NSControlStateValueOn;
    }
    NSControlStateValueOff
}
