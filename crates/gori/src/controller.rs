use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSApplicationDelegate,
    NSBaselineOffsetAttributeName, NSControlStateValue, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSFontAttributeName, NSFontWeightMedium, NSMenu, NSMenuDelegate,
    NSMenuItem, NSRunningApplication, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
    NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidActivateApplicationNotification,
};
use objc2_application_services::{
    kAXTrustedCheckOptionPrompt, AXIsProcessTrusted, AXIsProcessTrustedWithOptions,
};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_foundation::{
    ns_string, NSAttributedString, NSBundle, NSDictionary, NSNotification, NSNumber, NSRunLoop,
    NSRunLoopCommonModes, NSString, NSTimer,
};

use crate::switch_sound::SwitchSound;
use crate::tap::{InputMethod, Tap};
use crate::update::{self, Outcome, Update};
use crate::{log, login_item, secure_input};

const CHECK_SECONDS: f64 = 1.0;
const STATUS_FONT_SIZE: f64 = 17.0;
const STATUS_BASELINE_OFFSET: f64 = -1.5;
const POST_EVENT_REQUEST: u32 = 0;
const ACCESS_GRANTED: u32 = 0;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOHIDCheckAccess(request_type: u32) -> u32;
}

enum UpdateState {
    Idle,
    Running(Receiver<Result<Outcome, String>>),
    Finished(Result<Outcome, String>),
}

pub struct Ivars {
    input_method: RefCell<InputMethod>,
    tap: RefCell<Option<Tap>>,
    has_focus_changed: Cell<bool>,
    was_openkey_running: Cell<bool>,
    was_secure_input_on: Cell<bool>,
    tap_state: Cell<&'static str>,
    update_state: RefCell<UpdateState>,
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
            self.follow_permission(is_permitted());
            self.follow_openkey();
            self.observe_focus();
            self.schedule_checks();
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
            let is_idle = matches!(*self.ivars().update_state.borrow(), UpdateState::Idle);
            if is_idle {
                self.start_update_step(update::check);
            }
        }

        #[unsafe(method(modeItemClicked:))]
        fn mode_item_clicked(&self, _sender: &AnyObject) {
            self.toggle_mode();
        }

        #[unsafe(method(loginItemClicked:))]
        fn login_item_clicked(&self, _sender: &AnyObject) {
            if let Err(error) = login_item::toggle() {
                self.show_alert(
                    ns_string!("Could not change Start at Login"),
                    &error.localizedDescription(),
                );
            }
        }

        #[unsafe(method(focusChanged:))]
        fn focus_changed(&self, _notification: &NSNotification) {
            self.ivars().has_focus_changed.set(true);
        }

        #[unsafe(method(runChecks:))]
        fn run_checks(&self, _timer: &NSTimer) {
            // AppKit drains its own pool only when the app gets an event, which is rare here.
            autoreleasepool(|_| {
                self.follow_permission(is_permitted());
                self.follow_openkey();
                self.follow_secure_input();
                self.follow_update();
            });
        }

        #[unsafe(method(warnAboutOpenkey:))]
        fn warn_about_openkey(&self, _timer: &NSTimer) {
            self.show_alert(
                ns_string!("OpenKey is running"),
                ns_string!("Gori and OpenKey would both edit what you type. Please quit OpenKey."),
            );
        }

        #[unsafe(method(showUpdateResult:))]
        fn show_update_result(&self, _timer: &NSTimer) {
            // The result stays in place while another alert is open, and the next check tries again.
            if self.is_alert_open() {
                return;
            }
            match self.take_update_result() {
                Some(Ok(Outcome::UpToDate)) => self.show_alert(
                    ns_string!("Gori is up to date"),
                    &current_version_text(),
                ),
                Some(Ok(Outcome::Available(update))) => self.offer_update(update),
                Some(Ok(Outcome::Installed)) => self.restart(),
                Some(Err(reason)) => self.show_alert(
                    ns_string!("Could not update Gori"),
                    &NSString::from_str(&reason),
                ),
                None => {}
            }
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
            update_state: RefCell::new(UpdateState::Idle),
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

    fn schedule_checks(&self) {
        unsafe {
            let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                CHECK_SECONDS,
                self,
                sel!(runChecks:),
                None,
                true,
            );
            NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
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
            self.schedule_alert(sel!(warnAboutOpenkey:));
        }
    }

    /// The alert blocks its caller until it is closed, and a timer does not fire again during
    /// its own call. A separate timer lets the checks go on and waits for an open alert or menu
    /// to close.
    fn schedule_alert(&self, action: Sel) {
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                0.0, self, action, None, false,
            );
        }
    }

    fn start_update_step(&self, step: impl FnOnce() -> Result<Outcome, String> + Send + 'static) {
        let (sender, receiver) = mpsc::channel();
        self.ivars()
            .update_state
            .replace(UpdateState::Running(receiver));
        thread::spawn(move || sender.send(step()));
    }

    fn follow_update(&self) {
        let mut state = self.ivars().update_state.borrow_mut();
        if let UpdateState::Running(receiver) = &*state {
            let result = match receiver.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    Err("The update stopped unexpectedly.".to_string())
                }
            };
            *state = UpdateState::Finished(result);
        }
        if matches!(*state, UpdateState::Finished(_)) {
            self.schedule_alert(sel!(showUpdateResult:));
        }
    }

    fn take_update_result(&self) -> Option<Result<Outcome, String>> {
        let state = &self.ivars().update_state;
        match state.replace(UpdateState::Idle) {
            UpdateState::Finished(result) => Some(result),
            unfinished => {
                state.replace(unfinished);
                None
            }
        }
    }

    fn offer_update(&self, update: Update) {
        let title = NSString::from_str(&format!("Gori {} is available", update.version));
        let buttons = [ns_string!("Update and Restart"), ns_string!("Later")];
        if self.ask(&title, &current_version_text(), &buttons) {
            let bundle = bundle_path();
            self.start_update_step(move || update::install(update, &bundle));
        }
    }

    fn restart(&self) {
        if let Err(error) = update::reopen_after_exit(&bundle_path()) {
            log::write(&format!("restart failed: {error}"));
            self.show_alert(
                ns_string!("Could not restart Gori"),
                ns_string!("The update is installed. Please quit Gori and open it again."),
            );
            return;
        }
        NSApplication::sharedApplication(self.mtm()).terminate(None);
    }

    fn is_alert_open(&self) -> bool {
        NSApplication::sharedApplication(self.mtm())
            .modalWindow()
            .is_some()
    }

    fn show_alert(&self, title: &NSString, message: &NSString) {
        self.ask(title, message, &[]);
    }

    fn ask(&self, title: &NSString, message: &NSString, buttons: &[&NSString]) -> bool {
        if self.is_alert_open() {
            return false;
        }
        let mtm = self.mtm();
        // The replacement, `activate`, needs macOS 14.
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);

        let alert = NSAlert::new(mtm);
        alert.setMessageText(title);
        alert.setInformativeText(message);
        for button in buttons {
            alert.addButtonWithTitle(button);
        }
        alert.runModal() == NSAlertFirstButtonReturn
    }
}

fn current_version_text() -> Retained<NSString> {
    NSString::from_str(&format!("You have version {}.", update::CURRENT_VERSION))
}

fn bundle_path() -> PathBuf {
    NSBundle::mainBundle().bundlePath().to_string().into()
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
