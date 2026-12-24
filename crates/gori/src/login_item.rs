use objc2::rc::Retained;
use objc2_foundation::NSError;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

pub fn is_enabled() -> bool {
    unsafe { SMAppService::mainAppService().status() == SMAppServiceStatus::Enabled }
}

pub fn toggle() -> Result<(), Retained<NSError>> {
    let service = unsafe { SMAppService::mainAppService() };
    if is_enabled() {
        return unsafe { service.unregisterAndReturnError() };
    }
    unsafe { service.registerAndReturnError() }
}
