mod alert;
mod controller;
mod icon_image;
mod key;
mod log;
mod login_item;
mod mode_switch;
mod option_tap;
mod output;
mod secure_input;
mod status_icon;
mod switch_sound;
mod tap;
mod update;

use objc2::runtime::ProtocolObject;
use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;

use controller::Controller;

fn main() {
    // The default panic message can quote the text being processed, and typed text is never logged.
    std::panic::set_hook(Box::new(|panic| {
        if let Some(location) = panic.location() {
            log::write(&format!("panicked at {location}"));
        }
    }));

    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    let controller = Controller::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    app.run();
}
