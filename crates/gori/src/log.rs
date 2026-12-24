use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use objc2_foundation::NSDate;

/// Adds a line with the current time to `~/Library/Logs/Gori.log`. Typed keys never go in it.
pub fn write(message: &str) {
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let path = Path::new(&home).join("Library/Logs/Gori.log");
    // Typing goes on when the log cannot be written.
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} {message}", NSDate::now().description());
    }
}
