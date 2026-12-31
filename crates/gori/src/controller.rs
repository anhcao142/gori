use std::cell::{Cell, RefCell};
use std::env;
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSApplication, NSApplicationDelegate, NSCellImagePosition, NSControlStateValue,
    NSControlStateValueOff, NSControlStateValueOn, NSMenu, NSMenuDelegate, NSMenuItem,
    NSRunningApplication, NSStatusBar, NSStatusItem, NSVariableStatusItemLength, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_application_services::{
    kAXTrustedCheckOptionPrompt, AXIsProcessTrusted, AXIsProcessTrustedWithOptions,
};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_foundation::{
    ns_string, NSNotification, NSObjectNSThreadPerformAdditions, NSRunLoop, NSRunLoopCommonModes,
    NSString, NSTimer,
};

use crate::icon_image::{self, status_text};
use crate::status_icon::{Icon, StatusIcon};
use crate::switch_sound::SwitchSound;
use crate::tap::{InputMethod, Tap};
use crate::update::Stage;
use crate::{alert, log, login_item, secure_input, update};

const CHECK_SECONDS: f64 = 1.0;
const CHECK_SECONDS_WITH_TAP_ON: f64 = 10.0;
const POST_EVENT_REQUEST: u32 = 0;
const ACCESS_GRANTED: u32 = 0;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOHIDCheckAccess(request_type: u32) -> u32;
}

pub struct Ivars {
    input_method: RefCell<InputMethod>,
    tap: RefCell<Option<Tap>>,
    is_tap_retired: Cell<bool>,
    has_focus_changed: Cell<bool>,
    was_openkey_running: Cell<bool>,
    was_secure_input_on: Cell<bool>,
    tap_state: Cell<&'static str>,
    check_timer: RefCell<Option<Retained<NSTimer>>>,
    update_thread: RefCell<Option<JoinHandle<()>>>,
    reported_stage: Mutex<Stage>,
    status_icon: RefCell<StatusIcon>,
    shown_icon: Cell<Option<Icon>>,
    frame_timer: RefCell<Option<Retained<NSTimer>>>,
    switch_sound: Option<SwitchSound>,
    status_item: Retained<NSStatusItem>,
    update_item: Retained<NSMenuItem>,
    mode_item: Retained<NSMenuItem>,
    login_item: Retained<NSMenuItem>,
}

define_class!(
    /// Manages the menu bar and the event tap on the main thread. It tracks focus and
    /// Accessibility permission and warns when OpenKey is running.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GoriController"]
    #[ivars = Ivars]
    pub struct Controller;

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn application_did_finish_launching(&self, _notification: &NSNotification) {
            self.show_icon();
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
                self.update_stage_changed(Stage::Checking);
                let progress = UpdateProgress {
                    controller: self.retain(),
                };
                *update_thread = Some(thread::spawn(move || {
                    update::run_with_alerts(&|stage| progress.show(stage));
                }));
            }
        }

        #[unsafe(method(showReportedStage))]
        fn show_reported_stage(&self) {
            let stage = *self.ivars().reported_stage.lock().unwrap();
            self.update_stage_changed(stage);
        }

        #[unsafe(method(showNextFrame:))]
        fn show_next_frame(&self, _timer: &NSTimer) {
            self.show_icon();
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

struct UpdateProgress {
    controller: Retained<Controller>,
}

// The update thread only writes the shared stage under a lock and requests a main thread call.
// The main thread keeps the controller alive, so the update thread cannot free it.
unsafe impl Send for UpdateProgress {}

impl UpdateProgress {
    fn show(&self, stage: Stage) {
        *self.controller.ivars().reported_stage.lock().unwrap() = stage;
        // The old tap must stop before the new app starts, or both could edit the same keystrokes.
        let must_wait = stage == Stage::Restarting;
        unsafe {
            self.controller
                .performSelectorOnMainThread_withObject_waitUntilDone(
                    sel!(showReportedStage),
                    None,
                    must_wait,
                );
        }
    }
}

impl Drop for UpdateProgress {
    fn drop(&mut self) {
        self.show(Stage::Idle);
    }
}

impl Controller {
    /// Creates Gori's menu bar controller. Keep it alive for as long as the app runs.
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let status_bar = NSStatusBar::systemStatusBar();
        let is_updated = update::has_updated_argument(env::args_os());
        let this = Self::alloc(mtm).set_ivars(Ivars {
            input_method: RefCell::new(InputMethod::new()),
            tap: RefCell::new(None),
            is_tap_retired: Cell::new(false),
            has_focus_changed: Cell::new(false),
            was_openkey_running: Cell::new(false),
            was_secure_input_on: Cell::new(false),
            tap_state: Cell::new(""),
            check_timer: RefCell::new(None),
            update_thread: RefCell::new(None),
            reported_stage: Mutex::new(Stage::Idle),
            status_icon: RefCell::new(StatusIcon::new(is_updated, Instant::now())),
            shown_icon: Cell::new(None),
            frame_timer: RefCell::new(None),
            switch_sound: SwitchSound::load(),
            status_item: status_bar.statusItemWithLength(NSVariableStatusItemLength),
            update_item: menu_item(
                mtm,
                &NSString::from_str(Stage::Idle.menu_title()),
                sel!(updateItemClicked:),
            ),
            mode_item: menu_item(mtm, ns_string!("Type Vietnamese"), sel!(modeItemClicked:)),
            login_item: menu_item(mtm, ns_string!("Start at Login"), sel!(loginItemClicked:)),
        });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.attach_menu();
        this.fix_width();
        this
    }

    pub fn input_method(&self) -> &RefCell<InputMethod> {
        &self.ivars().input_method
    }

    /// Switches between Vietnamese and English and clears the current word.
    /// The menu bar letter changes to match the new mode.
    pub fn toggle_mode(&self) {
        self.input_method().borrow_mut().toggle_mode();
        self.ivars()
            .status_icon
            .borrow_mut()
            .mode_switched(Instant::now());
        if let Some(sound) = &self.ivars().switch_sound {
            sound.play();
        }
        self.show_icon();
    }

    /// Reports whether the active app or Space changed since the last check and clears the flag.
    pub fn take_focus_change(&self) -> bool {
        self.ivars().has_focus_changed.take()
    }

    /// Clears unfinished input when macOS disables the event tap.
    /// If Gori still has permission, it tries to turn the tap back on.
    pub fn tap_disabled(&self) {
        self.input_method().borrow_mut().forget_input();
        // Let the tap finish its own callback before the next permission check removes it.
        if is_permitted() {
            self.enable_tap();
        }
        self.show_icon();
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
        // Quit closes this copy only so the updated app can start and take over typing.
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
        menu.setAutoenablesItems(false);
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

    fn fix_width(&self) {
        let status_item = &self.ivars().status_item;
        if let Some(button) = status_item.button(self.mtm()) {
            button.setAttributedTitle(&status_text(ns_string!("V")));
            status_item.setLength(button.frame().size.width);
        }
    }

    fn follow_system(&self) {
        if self.ivars().is_tap_retired.get() {
            return;
        }
        // Gori can go a long time between events, so AppKit may keep temporary objects that long.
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
            self.show_icon();
            return;
        }
        // A tap that macOS does not turn on again is replaced, so Gori need not be restarted.
        self.stop_tap();
        if is_permitted {
            self.ivars().tap.replace(Tap::start(self));
        }
        self.log_tap_state(is_permitted);
        self.show_icon();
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
        let timer = self.start_timer(seconds, sel!(runChecks:));
        timer.setTolerance(seconds / 2.0);
        if let Some(old_timer) = self.ivars().check_timer.replace(Some(timer)) {
            old_timer.invalidate();
        }
    }

    fn start_timer(&self, seconds: f64, action: Sel) -> Retained<NSTimer> {
        unsafe {
            let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                seconds, self, action, None, false,
            );
            NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            timer
        }
    }

    fn update_stage_changed(&self, stage: Stage) {
        let ivars = self.ivars();
        if stage == Stage::Restarting {
            ivars.is_tap_retired.set(true);
            self.stop_tap();
        }
        ivars
            .status_icon
            .borrow_mut()
            .stage_changed(stage, Instant::now());
        let title = NSString::from_str(stage.menu_title());
        ivars.update_item.setTitle(&title);
        ivars.update_item.setEnabled(stage == Stage::Idle);
        self.show_icon();
    }

    fn show_icon(&self) {
        // Several frames can be drawn before AppKit drains its pool at the end of an event cycle.
        autoreleasepool(|_| {
            let ivars = self.ivars();
            let is_vietnamese = self.input_method().borrow().is_vietnamese();
            let now = Instant::now();
            let status_icon = ivars.status_icon.borrow();
            let has_warning = status_icon.has_warning(self.is_tap_on(), is_permitted);
            let icon = status_icon.icon(has_warning, is_vietnamese, now);
            let time_to_next_frame = status_icon.time_to_next_frame(icon, now);
            drop(status_icon);

            // Setting the same icon again can still make AppKit redraw the menu bar item.
            if ivars.shown_icon.replace(Some(icon)) != Some(icon) {
                self.draw(icon);
            }
            let timer = time_to_next_frame
                .map(|time| self.start_timer(time.as_secs_f64(), sel!(showNextFrame:)));
            if let Some(old_timer) = ivars.frame_timer.replace(timer) {
                old_timer.invalidate();
            }
        });
    }

    fn draw(&self, icon: Icon) {
        let Some(button) = self.ivars().status_item.button(self.mtm()) else {
            return;
        };
        let image = match icon {
            Icon::Warning => None,
            Icon::Letter {
                english_share,
                bar_position,
            } => icon_image::letter(english_share, bar_position),
            Icon::Updated => icon_image::check_mark(),
        };
        let text = NSString::from_str(icon.text());
        let position = if let Some(image) = &image {
            image.setAccessibilityDescription(Some(&text));
            NSCellImagePosition::ImageOnly
        } else {
            button.setAttributedTitle(&status_text(&text));
            NSCellImagePosition::NoImage
        };
        button.setImage(image.as_deref());
        button.setImagePosition(position);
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
