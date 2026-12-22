//! A crash log: if voidreel panics, what happened is written to `crash.txt` in its logs folder,
//! and the next start says so. Nothing is sent anywhere.

use std::path::{Path, PathBuf};

/// Where the crash log goes.
pub(crate) fn log_file() -> Option<PathBuf> {
    rune::dirs::AppDirs::new(crate::APP_ID).map(|d| d.logs().join("crash.txt"))
}

/// Writes a crash log when the app panics, then carries on with the usual panic report.
pub(crate) fn install() {
    let Some(file) = log_file() else { return };
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = write(&file, &report(&info.to_string()));
        previous(info);
    }));
}

/// The text of a crash log.
fn report(panic: &str) -> String {
    format!(
        "voidreel {} crashed.\n\n{panic}\n\nWindows {} · {}\n\nBacktrace:\n{}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH,
        std::env::consts::OS,
        std::backtrace::Backtrace::force_capture()
    )
}

fn write(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, text)
}

/// Whether the last run crashed. The log is kept, renamed to `last-crash.txt`, so the next
/// start doesn't report it again.
pub(crate) fn take_last() -> Option<PathBuf> {
    let file = log_file()?;
    let kept = file.with_file_name("last-crash.txt");
    std::fs::rename(&file, &kept).ok()?;
    Some(kept)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_report_names_the_version_and_the_panic() {
        let text = super::report("panicked at src/main.rs:1:1: boom");
        assert!(text.contains(env!("CARGO_PKG_VERSION")));
        assert!(text.contains("boom"));
    }
}
