//! Installing and removing voidreel.
//!
//! The setup file is voidreel.exe itself with a short footer after it (`MAGIC` and the length of
//! the app), so the installer has the app's own look, languages and logo, and the download is
//! hardly bigger than the app. Installing copies the app part into
//! `%LOCALAPPDATA%\Programs\voidreel` and registers it with Rune's per-user installer: Start menu
//! shortcut, Apps & features entry, "Open with" for videos, and an `install.json` receipt.
//! Apps & features runs `voidreel.exe --uninstall`, which shows the removal window; that window
//! runs Rune's quiet uninstall, which can remove a program that is still running.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

/// Marks a setup file: `MAGIC`, then the app's length as a little-endian `u64`, at the very end.
pub(crate) const MAGIC: &[u8; 16] = b"VOIDREEL-SETUP-1";
const FOOTER: u64 = 24;

/// The video types voidreel offers itself for under "Open with".
const VIDEO_TYPES: &[(&str, &str)] = &[
    ("mp4", "MP4 video"),
    ("m4v", "M4V video"),
    ("mov", "QuickTime video"),
    ("mkv", "Matroska video"),
    ("webm", "WebM video"),
    ("avi", "AVI video"),
    ("wmv", "Windows Media video"),
    ("mpg", "MPEG video"),
    ("mpeg", "MPEG video"),
    ("m2ts", "MPEG-2 TS video"),
    ("ts", "MPEG-2 TS video"),
    ("3gp", "3GP video"),
];

/// What this run of voidreel.exe is for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Mode {
    /// The video player.
    App,
    /// The setup window.
    Install,
    /// The removal window, for the install at this folder.
    Uninstall(Option<PathBuf>),
    /// Rune's quiet install or uninstall steps (no window).
    Quiet,
}

/// Works out the mode from the arguments and whether this file carries a setup footer.
/// `VOIDREEL_SETUP=install|uninstall` opens a window without either, for previews and tests.
pub(crate) fn mode() -> Mode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    mode_of(
        &args,
        std::env::var("VOIDREEL_SETUP").ok().as_deref(),
        || {
            std::env::current_exe()
                .ok()
                .and_then(|exe| app_len(&exe))
                .is_some()
        },
    )
}

fn mode_of(args: &[String], preview: Option<&str>, is_setup: impl FnOnce() -> bool) -> Mode {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("--uninstall-cleanup")
        || has("--install-windows")
        || (has("--uninstall") && has("--quiet"))
    {
        return Mode::Quiet;
    }
    if has("--uninstall") {
        let root = args
            .iter()
            .position(|a| a == "--root")
            .and_then(|i| args.get(i + 1))
            .map(PathBuf::from);
        return Mode::Uninstall(root);
    }
    match preview {
        Some("install") => return Mode::Install,
        Some("uninstall") => return Mode::Uninstall(None),
        _ => {}
    }
    // A snapshot or test run is never the installer.
    if !has("--snap") && is_setup() {
        Mode::Install
    } else {
        Mode::App
    }
}

/// The app's length if `exe` ends with a setup footer.
pub(crate) fn app_len(exe: &Path) -> Option<u64> {
    let mut f = File::open(exe).ok()?;
    let len = f.metadata().ok()?.len();
    if len < FOOTER {
        return None;
    }
    f.seek(SeekFrom::Start(len - FOOTER)).ok()?;
    let mut tail = [0u8; FOOTER as usize];
    f.read_exact(&mut tail).ok()?;
    if &tail[..16] != MAGIC {
        return None;
    }
    let app = u64::from_le_bytes(tail[16..].try_into().ok()?);
    (app > 0 && app + FOOTER == len).then_some(app)
}

/// voidreel as Windows should know it. Without `file_types`, it doesn't add itself to "Open with".
pub(crate) fn product(file_types: bool) -> rune_update::win_install::ProductSpec {
    use rune_update::win_install::{ProductSpec, WinFileAssoc};
    let mut spec = ProductSpec::new(
        "voidreel",
        crate::APP_ID,
        "voidreel.exe",
        env!("CARGO_PKG_VERSION"),
    );
    // voidreel opens files and links it's given; it has no voidreel:// links of its own.
    spec.scheme = String::new();
    spec.publisher = "voidreel".into();
    if file_types {
        spec.file_types = VIDEO_TYPES
            .iter()
            .map(|(ext, about)| {
                WinFileAssoc::new(*ext, format!("voidreel.{ext}"))
                    .with_description(*about)
                    .with_role("Viewer")
            })
            .collect();
    }
    spec
}

/// Where voidreel is installed, or where it goes by default.
pub(crate) fn installed() -> Option<PathBuf> {
    rune_update::win_install::installed_root(&product(false))
}

pub(crate) fn default_root() -> Option<PathBuf> {
    installed().or_else(|| rune_update::win_install::default_root(&product(false)))
}

/// What the install or removal reports while it works.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event {
    Step(&'static str),
    Progress(f32),
    Done(PathBuf),
    Failed(String),
}

/// Copies the first `len` bytes of `src` to `dest`, reporting progress, and only replaces
/// `dest` once the copy is whole.
pub(crate) fn copy_app(
    src: &Path,
    len: u64,
    dest: &Path,
    progress: &dyn Fn(f32),
) -> Result<(), String> {
    let part = dest.with_extension("exe.partial");
    let result = (|| -> std::io::Result<()> {
        let mut from = File::open(src)?;
        let mut to = File::create(&part)?;
        let mut buf = vec![0u8; 1 << 20];
        let mut done = 0u64;
        while done < len {
            let want = ((len - done) as usize).min(buf.len());
            from.read_exact(&mut buf[..want])?;
            to.write_all(&buf[..want])?;
            done += want as u64;
            progress(done as f32 / len as f32);
        }
        to.sync_all()
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(format!("Couldn't copy voidreel: {e}"));
    }
    // Antivirus scanners hold new files for a moment.
    let mut last = None;
    for _ in 0..40 {
        let _ = std::fs::remove_file(dest);
        match std::fs::rename(&part, dest) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = std::fs::remove_file(&part);
    Err(format!(
        "Couldn't put voidreel in place: {}",
        last.map(|e| e.to_string()).unwrap_or_default()
    ))
}

/// Installs voidreel into `root`. Runs on a background thread.
pub(crate) fn install(root: &Path, desktop: bool, file_types: bool, tx: &Sender<Event>) {
    let send = |e: Event| {
        let _ = tx.send(e);
    };
    match install_steps(root, desktop, file_types, &send) {
        Ok(exe) => send(Event::Done(exe)),
        Err(e) => send(Event::Failed(e)),
    }
}

fn install_steps(
    root: &Path,
    desktop: bool,
    file_types: bool,
    send: &dyn Fn(Event),
) -> Result<PathBuf, String> {
    use rune_update::win_install as wi;
    let spec = product(file_types);
    let place = wi::InstallLocation::resolve(&spec, Some(root))?;
    let root = place.root().to_path_buf();
    if place.running() {
        send(Event::Step("Closing voidreel…"));
        if !place.close_running(Duration::from_secs(8), true) {
            return Err("voidreel is still open. Close it and try again.".into());
        }
    }
    send(Event::Step("Copying voidreel…"));
    std::fs::create_dir_all(&root).map_err(|e| format!("Couldn't make {}: {e}", root.display()))?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let len = match app_len(&me) {
        Some(len) => len,
        // A preview run copies itself whole.
        None => std::fs::metadata(&me).map_err(|e| e.to_string())?.len(),
    };
    let exe = root.join(&spec.exe);
    copy_app(&me, len, &exe, &|f| send(Event::Progress(f * 0.85)))?;
    send(Event::Step("Adding voidreel to the Start menu…"));
    wi::write_receipt(&spec, &root)?;
    send(Event::Progress(0.92));
    wi::register(&spec, &root, desktop)?;
    if file_types {
        crate::default_app::register(&exe, &video_exts())?;
    }
    send(Event::Progress(1.0));
    Ok(exe)
}

/// Removes the install at `root` by running Rune's quiet uninstall from this copy, and with
/// `purge` also settings, library, posters and the download tools. Runs on a background thread.
pub(crate) fn uninstall(root: &Path, purge: bool, tx: &Sender<Event>) {
    let send = |e: Event| {
        let _ = tx.send(e);
    };
    send(Event::Step("Removing voidreel…"));
    send(Event::Progress(0.2));
    let Ok(me) = std::env::current_exe() else {
        send(Event::Failed("Couldn't find the uninstaller.".into()));
        return;
    };
    let mut cmd = crate::download::quiet(&me);
    cmd.args(["--uninstall", "--quiet", "--root"]).arg(root);
    if purge {
        cmd.arg("--purge");
    }
    match cmd.status() {
        Ok(s) if s.success() => {}
        Ok(_) => {
            send(Event::Failed(
                "Windows didn't let voidreel be removed. Close voidreel and try again.".into(),
            ));
            return;
        }
        Err(e) => {
            send(Event::Failed(format!("Couldn't run the uninstaller: {e}")));
            return;
        }
    }
    send(Event::Progress(0.8));
    if purge && let Some(dirs) = rune::dirs::AppDirs::new(crate::APP_ID) {
        for dir in [dirs.data(), dirs.cache(), dirs.logs()] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    send(Event::Progress(1.0));
    send(Event::Done(root.to_path_buf()));
}

/// The extensions voidreel registers itself for.
fn video_exts() -> Vec<&'static str> {
    VIDEO_TYPES.iter().map(|(ext, _)| *ext).collect()
}

/// Lists this installed copy on Windows' Default apps page if it handles videos but isn't
/// listed yet (installs made before voidreel listed itself there).
pub(crate) fn list_for_default_apps() {
    if crate::default_app::registered() {
        return;
    }
    let (Ok(me), Some(root)) = (std::env::current_exe(), installed()) else {
        return;
    };
    if !rune_update::win_install::same_path(me.parent().unwrap_or(&me), &root) {
        return;
    }
    let handles_videos = crate::default_app::opens("mp4");
    if handles_videos {
        let _ = crate::default_app::register(&me, &video_exts());
    }
}

/// Rune's quiet install and uninstall steps; exits when they're done.
pub(crate) fn run_quiet() -> ! {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--uninstall") {
        let root = args
            .iter()
            .position(|a| a == "--root")
            .and_then(|i| args.get(i + 1))
            .map(PathBuf::from);
        crate::default_app::unregister(root.as_deref());
    }
    rune_update::win_install::run_if_asked_with_product(
        || Some(product(true)),
        || rune::dirs::AppDirs::new(crate::APP_ID).map(|d| d.data().to_path_buf()),
    );
    std::process::exit(0)
}

/// The removal window must not run from the folder it removes: it copies itself to the temp
/// folder and starts from there. Returns whether it did (the caller then exits).
pub(crate) fn hop_out_of(root: &Path) -> bool {
    let Ok(me) = std::env::current_exe() else {
        return false;
    };
    let inside = me
        .parent()
        .is_some_and(|dir| rune_update::win_install::same_path(dir, root));
    if !inside {
        return false;
    }
    let copy = std::env::temp_dir().join(format!("voidreel-uninstall-{}.exe", std::process::id()));
    if std::fs::copy(&me, &copy).is_err() {
        return false;
    }
    crate::download::quiet(&copy)
        .args(["--uninstall", "--root"])
        .arg(root)
        .spawn()
        .is_ok()
}

/// Once this temporary uninstaller exits, deletes it.
pub(crate) fn delete_self_later() {
    let Ok(me) = std::env::current_exe() else {
        return;
    };
    let temp = std::env::temp_dir();
    if !me.starts_with(&temp) {
        return;
    }
    use std::os::windows::process::CommandExt;
    let _ = crate::download::quiet("cmd")
        .raw_arg(delete_later_command(&me))
        .spawn();
}

/// A `cmd` line that keeps trying to delete `path` every second for two minutes, so it goes as
/// soon as the window holding it closes. Passed raw: Rust's own quoting escapes `"` as `\"`,
/// which `cmd` doesn't understand.
pub(crate) fn delete_later_command(path: &Path) -> String {
    let p = path.display();
    format!(
        "/d /c for /l %i in (1,1,120) do (if exist \"{p}\" (del /f /q \"{p}\" 2>nul & ping 127.0.0.1 -n 2 >nul))"
    )
}

/// Starts the installed voidreel on its own.
pub(crate) fn launch(exe: &Path) {
    let _ = std::process::Command::new(exe).spawn();
}

/// Opens Windows' Default apps page, where people can make voidreel their player.
pub(crate) fn open_default_apps() {
    crate::default_app::open_settings();
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_cleanup_waits_for_the_file_to_be_let_go_then_deletes_it() {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::process::CommandExt;
        let dir = std::env::temp_dir().join(format!("voidreel-del-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("held copy.exe");
        std::fs::write(&file, b"x").unwrap();
        // Held without delete sharing, like a running exe.
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap();
        let mut cleanup = crate::download::quiet("cmd")
            .raw_arg(delete_later_command(&file))
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        assert!(file.exists(), "deleted while still held");
        drop(held);
        let mut gone = false;
        for _ in 0..50 {
            if !file.exists() {
                gone = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = cleanup.kill();
        let _ = cleanup.wait();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(gone, "still there after it was let go");
    }
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn picks_the_mode_from_arguments_and_the_footer() {
        assert_eq!(mode_of(&args(&[]), None, || false), Mode::App);
        assert_eq!(mode_of(&args(&[]), None, || true), Mode::Install);
        assert_eq!(
            mode_of(&args(&["--snap", "x.png"]), None, || true),
            Mode::App
        );
        assert_eq!(
            mode_of(&args(&["--uninstall"]), None, || false),
            Mode::Uninstall(None)
        );
        assert_eq!(
            mode_of(&args(&["--uninstall", "--root", "C:\\v"]), None, || false),
            Mode::Uninstall(Some("C:\\v".into()))
        );
        assert_eq!(
            mode_of(&args(&["--uninstall", "--quiet"]), None, || false),
            Mode::Quiet
        );
        assert_eq!(
            mode_of(&args(&[]), Some("install"), || false),
            Mode::Install
        );
        assert_eq!(
            mode_of(&args(&["C:\\video.mp4"]), None, || false),
            Mode::App
        );
    }

    #[test]
    fn finds_the_app_inside_a_setup_file_and_copies_it_out() {
        let dir = std::env::temp_dir().join(format!("voidreel-setup-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let app: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        let mut setup = app.clone();
        setup.extend_from_slice(MAGIC);
        setup.extend_from_slice(&(app.len() as u64).to_le_bytes());
        let setup_path = dir.join("voidreel-setup.exe");
        std::fs::write(&setup_path, &setup).unwrap();
        assert_eq!(app_len(&setup_path), Some(app.len() as u64));
        let plain = dir.join("plain.exe");
        std::fs::write(&plain, &app).unwrap();
        assert_eq!(app_len(&plain), None);

        let seen = std::cell::Cell::new(0.0f32);
        let dest = dir.join("voidreel.exe");
        copy_app(&setup_path, app.len() as u64, &dest, &|f| seen.set(f)).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), app);
        assert_eq!(seen.get(), 1.0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn offers_itself_for_videos_without_a_link_scheme() {
        let spec = product(true);
        assert!(spec.effective_schemes().is_empty());
        assert_eq!(spec.exe, "voidreel.exe");
        assert!(spec.file_types.iter().any(|f| f.ext == "mkv"));
        assert!(product(false).file_types.is_empty());
    }
}
