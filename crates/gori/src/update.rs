use std::ffi::{c_char, c_int, c_uint, CString, OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use objc2_app_kit::NSRunningApplication;
use objc2_foundation::NSBundle;

use crate::{alert, log};

const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const RELEASE_URL: &str = "https://github.com/anhcao142/gori/releases/latest/download/Gori.zip";
const MAX_DOWNLOAD_SECONDS: &str = "60";
const MAX_DOWNLOAD_BYTES: &str = "52428800";
const SIGNATURE_REQUIREMENT: &str = r#"identifier "io.github.anhcao142.gori" and certificate leaf = H"513C9E1A6DFAE26A6740BBE98CDF8E906F353CE9""#;
const UPDATED_ARGUMENT: &str = "--updated";
// A late launch after a manual retry can leave two copies running. Quit one to stop double edits.
const START_LIMIT: Duration = Duration::from_secs(20);
const START_CHECK_INTERVAL: Duration = Duration::from_millis(100);

const RENAME_SWAP: c_uint = 2;

extern "C" {
    fn _exit(status: c_int) -> !;
    fn renamex_np(from: *const c_char, to: *const c_char, flags: c_uint) -> c_int;
}

/// The current stage of an update, used to show progress in the menu and its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Idle,
    Checking,
    DialogOpen,
    Installing,
    Restarting,
}

impl Stage {
    /// Returns the text for the update menu item at this stage.
    pub fn menu_title(self) -> &'static str {
        match self {
            Self::Idle => "Check for Updates…",
            Self::Checking => "Checking for Updates…",
            Self::DialogOpen => "Update Dialog Is Open",
            Self::Installing => "Installing Update…",
            Self::Restarting => "Restarting Gori…",
        }
    }
}

struct Update {
    version: String,
    directory: TemporaryDirectory,
}

struct TemporaryDirectory {
    path: PathBuf,
}

impl TemporaryDirectory {
    fn new() -> Result<Self, String> {
        let path = run(
            Command::new("/usr/bin/mktemp").arg("-d"),
            "A temporary folder could not be created.",
        )?;
        Ok(Self { path: path.into() })
    }

    fn app(&self) -> PathBuf {
        self.path.join("Gori.app")
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.path) {
            log::write(&format!("temporary update folder not deleted: {error}"));
        }
    }
}

/// Checks for an update and asks before installing it. Run this on the update thread
/// because the download and alerts block. When the restart begins, `show_stage` must
/// stop the old tap before returning. This process exits even if the new app fails to start.
pub fn run_with_alerts(show_stage: &dyn Fn(Stage)) {
    if let Err(reason) = check_and_install(show_stage) {
        log::write(&format!("update failed: {reason}"));
        show_stage(Stage::DialogOpen);
        alert::show("Could not update Gori", &reason);
    }
}

/// Returns whether Gori was launched with the argument used for an update restart.
pub fn has_updated_argument(mut arguments: impl Iterator<Item = OsString>) -> bool {
    arguments.any(|argument| argument == UPDATED_ARGUMENT)
}

/// Returns the path to the running app bundle.
pub fn bundle_path() -> PathBuf {
    NSBundle::mainBundle().bundlePath().to_string().into()
}

fn check_and_install(show_stage: &dyn Fn(Stage)) -> Result<(), String> {
    log::write("update check started");
    let current_version = format!("You have version {CURRENT_VERSION}.");
    let Some(update) = find_update()? else {
        show_stage(Stage::DialogOpen);
        alert::show("Gori is up to date", &current_version);
        return Ok(());
    };
    let title = format!("Gori {} is available", update.version);
    show_stage(Stage::DialogOpen);
    if !alert::ask(
        &title,
        &current_version,
        "Update and Restart",
        Some("Later"),
    ) {
        return Ok(());
    }
    show_stage(Stage::Installing);
    let bundle = bundle_path();
    install_app(&update.directory.app(), &bundle)?;
    log::write(&format!("update installed: {}", update.version));
    drop(update);
    restart(&bundle, show_stage)
}

fn restart(bundle: &Path, show_stage: &dyn Fn(Stage)) -> ! {
    show_stage(Stage::Restarting);
    if let Err(reason) = start_new_app(bundle, START_LIMIT) {
        log::write(&format!("restart failed: {reason}"));
        alert::show(
            "Could not restart Gori",
            "The update is installed. Please open Gori again.",
        );
    }
    // This runs outside the main thread, where `exit` could clean up what AppKit still uses.
    unsafe { _exit(0) };
}

fn start_new_app(bundle: &Path, limit: Duration) -> Result<(), String> {
    let bundle_id = NSBundle::mainBundle()
        .bundleIdentifier()
        .ok_or("this app has no bundle identifier")?;
    let running_apps =
        || NSRunningApplication::runningApplicationsWithBundleIdentifier(&bundle_id).to_vec();
    let old_apps = running_apps();
    // When an app exits, launchd can also end the processes left in its process group.
    Command::new("/usr/bin/open")
        .arg("-n")
        .arg(bundle)
        .args(["--args", UPDATED_ARGUMENT])
        .process_group(0)
        .spawn()
        .map_err(|error| error.to_string())?;
    let has_started = wait_until(limit, || {
        has_new_app(&old_apps, &running_apps(), |app| app.isFinishedLaunching())
    });
    if !has_started {
        return Err("the new version did not start in time".to_string());
    }
    Ok(())
}

fn has_new_app<App: PartialEq>(
    old_apps: &[App],
    apps: &[App],
    is_ready: impl Fn(&App) -> bool,
) -> bool {
    apps.iter()
        .any(|app| !old_apps.contains(app) && is_ready(app))
}

fn wait_until(limit: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        let is_last_check = start.elapsed() >= limit;
        if condition() {
            return true;
        }
        if is_last_check {
            return false;
        }
        thread::sleep(START_CHECK_INTERVAL);
    }
}

fn find_update() -> Result<Option<Update>, String> {
    if std::env::consts::ARCH != "aarch64" {
        return Err(
            "Updates are built for Apple silicon only. Please build the new version yourself."
                .to_string(),
        );
    }
    let directory = TemporaryDirectory::new()?;
    let archive = directory.path.join("Gori.zip");
    download(&archive)?;
    run(
        Command::new("/usr/bin/ditto")
            .arg("-xk")
            .arg(&archive)
            .arg(&directory.path),
        "The download could not be unpacked.",
    )?;

    let app = directory.app();
    verify(&app)?;
    let version = read_version(&app)?;
    log::write(&format!("update check found version {version}"));
    if !is_newer(&version, CURRENT_VERSION)? {
        return Ok(None);
    }
    Ok(Some(Update { version, directory }))
}

fn download(archive: &Path) -> Result<(), String> {
    run(
        Command::new("/usr/bin/curl")
            .args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--proto", "=https", "--proto-redir", "=https"])
            .args(["--max-time", MAX_DOWNLOAD_SECONDS])
            .args(["--max-filesize", MAX_DOWNLOAD_BYTES])
            .arg("--output")
            .arg(archive)
            .arg(RELEASE_URL),
        "The latest version could not be downloaded.",
    )?;
    Ok(())
}

fn verify(app: &Path) -> Result<(), String> {
    run(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict"])
            .arg(format!("-R={SIGNATURE_REQUIREMENT}"))
            .arg(app),
        "The new version did not pass the signature check.",
    )?;
    Ok(())
}

fn read_version(app: &Path) -> Result<String, String> {
    run(
        Command::new("/usr/bin/plutil")
            .args(["-extract", "CFBundleShortVersionString", "raw"])
            .arg(app.join("Contents/Info.plist")),
        "The version of the download could not be read.",
    )
}

fn is_newer(version: &str, current: &str) -> Result<bool, String> {
    Ok(parse_version(version)? > parse_version(current)?)
}

fn parse_version(text: &str) -> Result<[u32; 3], String> {
    let numbers: Option<Vec<u32>> = text.split('.').map(|part| part.parse().ok()).collect();
    numbers
        .and_then(|numbers| numbers.try_into().ok())
        .ok_or_else(|| format!("\"{text}\" is not a version Gori can read."))
}

fn install_app(app: &Path, bundle: &Path) -> Result<(), String> {
    if bundle.extension() != Some(OsStr::new("app")) {
        return Err("Gori is not running from an app that can be replaced.".to_string());
    }
    let name = bundle.file_name().unwrap_or_default().to_string_lossy();
    let new_bundle = bundle.with_file_name(format!(".{name}.new"));
    // An update that was cut off can leave this behind, and it would make every later one fail.
    remove_leftover(&new_bundle)?;

    let result = copy_verified(app, &new_bundle).and_then(|()| {
        swap(bundle, &new_bundle)
            .map_err(|error| format!("The new version could not be put in place: {error}."))
    });
    // After a swap this is the old version.
    if let Err(error) = fs::remove_dir_all(&new_bundle) {
        log::write(&format!("{} not deleted: {error}", new_bundle.display()));
    }
    result
}

fn remove_leftover(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    fs::remove_dir_all(path).map_err(|error| {
        format!(
            "{} from an earlier update could not be deleted: {error}.",
            path.display()
        )
    })
}

fn copy_verified(app: &Path, new_bundle: &Path) -> Result<(), String> {
    run(
        Command::new("/usr/bin/ditto").arg(app).arg(new_bundle),
        "The new version could not be copied to the folder Gori is in.",
    )?;
    verify(new_bundle)
}

/// Exchanges two bundles in one step, so a crash cannot leave the folder without an app.
fn swap(bundle: &Path, new_bundle: &Path) -> io::Result<()> {
    let bundle = CString::new(bundle.as_os_str().as_bytes())?;
    let new_bundle = CString::new(new_bundle.as_os_str().as_bytes())?;
    let status = unsafe { renamex_np(new_bundle.as_ptr(), bundle.as_ptr(), RENAME_SWAP) };
    if status != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn run(command: &mut Command, failure: &str) -> Result<String, String> {
    let output = command.output().map_err(|error| {
        log::write(&format!("{:?}: {error}", command.get_program()));
        failure.to_string()
    })?;
    if !output.status.success() {
        let details = String::from_utf8_lossy(&output.stderr);
        log::write(&format!("{:?}: {}", command.get_program(), details.trim()));
        return Err(failure.to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder {
        directory: TemporaryDirectory,
    }

    impl Folder {
        fn new() -> Self {
            Self {
                directory: TemporaryDirectory::new().unwrap(),
            }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.directory.path.join(name)
        }

        fn add_bundle(&self, name: &str, content: &str) -> PathBuf {
            let bundle = self.path(name);
            fs::create_dir(&bundle).unwrap();
            fs::write(bundle.join("content"), content).unwrap();
            bundle
        }
    }

    fn content(bundle: &Path) -> String {
        fs::read_to_string(bundle.join("content")).unwrap()
    }

    #[test]
    fn only_a_higher_version_is_newer() {
        for (version, current, expected) in [
            ("0.1.0", "0.1.0", false),
            ("0.1.1", "0.1.0", true),
            ("0.2.0", "0.1.0", true),
            ("0.0.9", "0.1.0", false),
            ("0.10.0", "0.9.0", true),
            ("0.9.0", "0.10.0", false),
        ] {
            assert_eq!(
                is_newer(version, current),
                Ok(expected),
                "{version} vs {current}"
            );
        }
    }

    #[test]
    fn a_version_that_is_not_three_numbers_is_an_error() {
        for text in ["", "1", "0.1", "0.1.0.0", "0.1.x", "v0.1.0", "0.1.-1"] {
            assert!(is_newer(text, "0.1.0").is_err(), "{text}");
        }
    }

    #[test]
    fn only_the_restart_after_an_update_has_the_updated_argument() {
        for (arguments, expected) in [
            (vec!["gori"], false),
            (vec!["gori", "updated"], false),
            (vec!["gori", "--updated"], true),
        ] {
            let result = has_updated_argument(arguments.iter().map(OsString::from));
            assert_eq!(result, expected, "{arguments:?}");
        }
    }

    #[test]
    fn only_a_new_app_that_finished_launching_ends_the_wait() {
        let old_apps = [1, 2];
        for (apps, ready_apps, expected) in [
            (vec![], vec![], false),
            (vec![1, 2], vec![1, 2], false),
            (vec![1, 2, 3], vec![1, 2], false),
            (vec![1, 2, 3], vec![1, 2, 3], true),
            (vec![3], vec![3], true),
        ] {
            let result = has_new_app(&old_apps, &apps, |app| ready_apps.contains(app));
            assert_eq!(result, expected, "{apps:?}, ready {ready_apps:?}");
        }
    }

    #[test]
    fn the_wait_ends_when_the_condition_holds_or_the_time_is_up() {
        let mut check_count = 0;
        let is_third_check = || {
            check_count += 1;
            check_count == 3
        };
        assert!(wait_until(Duration::from_secs(60), is_third_check));
        assert_eq!(check_count, 3);

        assert!(!wait_until(Duration::ZERO, || false));
    }

    #[test]
    fn a_launch_around_the_last_check_before_the_limit_counts() {
        let limit = START_CHECK_INTERVAL * 3 / 2;
        for launch_time in [
            START_CHECK_INTERVAL * 9 / 10,
            START_CHECK_INTERVAL * 11 / 10,
        ] {
            let start = Instant::now();
            assert!(
                wait_until(limit, || start.elapsed() >= launch_time),
                "{launch_time:?}"
            );
        }
    }

    #[test]
    fn a_swap_exchanges_the_bundles() {
        let folder = Folder::new();
        let bundle = folder.add_bundle("Gori.app", "old");
        let new_bundle = folder.add_bundle("new", "new");

        swap(&bundle, &new_bundle).unwrap();

        assert_eq!(content(&bundle), "new");
        assert_eq!(content(&new_bundle), "old");
    }

    #[test]
    fn a_failed_swap_keeps_the_old_bundle() {
        let folder = Folder::new();
        let bundle = folder.add_bundle("Gori.app", "old");

        assert!(swap(&bundle, &folder.path("new")).is_err());

        assert_eq!(content(&bundle), "old");
    }

    #[test]
    fn a_folder_that_is_not_an_app_is_left_alone() {
        let folder = Folder::new();
        let bundle = folder.add_bundle("debug", "old");
        let app = folder.add_bundle("Gori.app", "new");

        assert!(install_app(&app, &bundle).is_err());

        assert_eq!(content(&bundle), "old");
    }
}
