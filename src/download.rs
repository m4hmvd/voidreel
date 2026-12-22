//! Saving videos from links (YouTube, TikTok, Instagram, X, Facebook, Reddit, Vimeo and the
//! other sites yt-dlp knows) to a folder, with progress, using yt-dlp.

use crate::i18n::{t, tf};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// Where voidreel keeps its own copy of yt-dlp, when it fetched one.
pub(crate) fn own_ytdlp() -> Option<PathBuf> {
    rune::dirs::AppDirs::new(crate::APP_ID).map(|d| d.data().join("bin").join("yt-dlp.exe"))
}

/// The yt-dlp to run: `VOIDREEL_YTDLP` if set, else voidreel's own copy if it has one, else
/// the one on `PATH`.
pub(crate) fn ytdlp() -> PathBuf {
    if let Some(p) = std::env::var_os("VOIDREEL_YTDLP").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    own_ytdlp()
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("yt-dlp"))
}

/// A command that shows no console window.
pub(crate) fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Whether yt-dlp can be run.
pub(crate) fn have_ytdlp() -> bool {
    quiet(ytdlp())
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Whether FFmpeg is on `PATH`. With it, yt-dlp joins the best streams of any kind itself;
/// without it, voidreel joins H.264 video and AAC sound with its own `mp4mux`.
pub(crate) fn have_ffmpeg() -> bool {
    quiet("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Whether the download tools are ready: yt-dlp is all voidreel needs.
pub(crate) fn have_tools() -> bool {
    have_ytdlp()
}

/// The folder downloads go to unless the user picks another: `Downloads\voidreel`.
pub(crate) fn default_dir() -> Option<PathBuf> {
    rune::dirs::home().map(|h| h.join("Downloads").join("voidreel"))
}

/// Fetches yt-dlp if it's missing. Runs on the calling thread.
pub(crate) fn fetch_tools() -> Result<(), String> {
    if have_ytdlp() { Ok(()) } else { fetch_ytdlp() }
}

const YTDLP_EXE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const YTDLP_SUMS: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";
/// How long voidreel's copy of yt-dlp goes before it looks for a newer one.
const YTDLP_CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 60 * 60);

/// Windows' own curl, HTTPS only, failing on HTTP errors.
fn curl() -> Command {
    let mut cmd = quiet("curl.exe");
    cmd.args([
        "--fail",
        "--location",
        "--silent",
        "--show-error",
        "--proto",
        "=https",
        "--max-time",
        "300",
    ]);
    cmd
}

/// Downloads `url` into memory as text.
pub(crate) fn fetch_text(url: &str) -> Result<String, String> {
    let out = curl()
        .arg(url)
        .output()
        .map_err(|e| format!("Couldn't run curl: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

/// The SHA-256 of a file, in lowercase hex.
fn sha256_file(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Finds `name`'s hash in a `sha256sum`-style list ("<hex>  <name>" per line).
fn listed_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        let file = file.trim_start().trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// Downloads `url` to `target` through a `.part` file, keeping it only if its SHA-256 is
/// `expected`.
fn fetch_verified(url: &str, target: &Path, expected: &str) -> Result<(), String> {
    let dir = target.parent().ok_or(t("No folder for yt-dlp."))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
    let part = target.with_extension("part");
    let out = curl()
        .arg("--output")
        .arg(&part)
        .arg(url)
        .output()
        .map_err(|e| format!("Couldn't run curl: {e}"))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&part);
        let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(tf("Couldn't download yt-dlp. {why}", &[("why", &why)]));
    }
    let actual = sha256_file(&part).map_err(|e| format!("Couldn't read {}: {e}", part.display()));
    if actual.as_deref() != Ok(expected) {
        let _ = std::fs::remove_file(&part);
        return Err(t(
            "The downloaded yt-dlp didn't match its published checksum, so voidreel deleted it.",
        )
        .into());
    }
    // Antivirus scans a new file right after it lands and holds it open meanwhile: retry.
    let mut renamed = std::fs::rename(&part, target);
    for _ in 0..40 {
        if renamed.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
        renamed = std::fs::rename(&part, target);
    }
    renamed.map_err(|e| format!("Couldn't save {}: {e}", target.display()))
}

/// The SHA-256 yt-dlp publishes for its latest `yt-dlp.exe`.
fn latest_ytdlp_hash() -> Result<String, String> {
    let sums = fetch_text(YTDLP_SUMS)
        .map_err(|why| tf("Couldn't download yt-dlp. {why}", &[("why", &why)]))?;
    listed_hash(&sums, "yt-dlp.exe").ok_or_else(|| {
        tf(
            "Couldn't download yt-dlp. {why}",
            &[("why", &"SHA2-256SUMS has no yt-dlp.exe")],
        )
    })
}

/// Fetches the latest yt-dlp.exe from its GitHub releases into voidreel's own folder, using the
/// `curl` that ships with Windows, and checks it against the SHA-256 yt-dlp publishes beside
/// it. Runs on the calling thread.
pub(crate) fn fetch_ytdlp() -> Result<(), String> {
    let target = own_ytdlp().ok_or("voidreel has no folder to keep yt-dlp in.")?;
    let mut result = Err(String::new());
    // A release landing between the two requests makes the hash and the file disagree once.
    for _ in 0..2 {
        result = latest_ytdlp_hash().and_then(|hash| fetch_verified(YTDLP_EXE, &target, &hash));
        if result.is_ok() {
            break;
        }
    }
    result?;
    if have_ytdlp() {
        Ok(())
    } else {
        Err(t("The downloaded yt-dlp doesn't run.").into())
    }
}

/// Whether downloads run voidreel's own copy of yt-dlp (not `VOIDREEL_YTDLP` or one on `PATH`),
/// which voidreel may replace.
fn uses_own_ytdlp() -> bool {
    std::env::var_os("VOIDREEL_YTDLP").is_none_or(|p| p.is_empty())
        && own_ytdlp().is_some_and(|p| p.is_file())
}

/// Brings voidreel's own yt-dlp up to date. Unless `force`, does nothing when it was checked in
/// the last week. Returns whether it was replaced. Runs on the calling thread.
pub(crate) fn refresh_ytdlp(force: bool) -> Result<bool, String> {
    if !uses_own_ytdlp() {
        return Ok(false);
    }
    let Some(own) = own_ytdlp() else {
        return Ok(false);
    };
    let checked = std::fs::metadata(&own)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| at.elapsed().ok());
    if !force && checked.is_some_and(|age| age < YTDLP_CHECK_EVERY) {
        return Ok(false);
    }
    let latest = latest_ytdlp_hash()?;
    if sha256_file(&own).is_ok_and(|have| have == latest) {
        // Up to date: remember when that was known, in the file's own date.
        if let Ok(f) = std::fs::File::options().write(true).open(&own) {
            let _ = f.set_modified(std::time::SystemTime::now());
        }
        return Ok(false);
    }
    fetch_ytdlp().map(|()| true)
}

/// What a running download reports.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Event {
    Title(String),
    Progress {
        percent: f32,
        speed: String,
        eta: String,
    },
    Done(PathBuf),
    Failed(String),
    /// A line to show in place of the progress, such as "Updating yt-dlp…".
    Note(String),
}

/// One video being saved.
pub(crate) struct Download {
    pub(crate) id: u32,
    pub(crate) title: String,
    pub(crate) percent: f32,
    pub(crate) detail: String,
    pub(crate) state: State,
    /// Whether voidreel plays the video once it's saved (Play on a site that can't stream).
    pub(crate) play_when_done: bool,
    events: Receiver<Event>,
    child: Arc<Mutex<Option<Child>>>,
    cancelled: Arc<AtomicBool>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum State {
    Running,
    Done(PathBuf),
    Failed(String),
}

impl Download {
    /// Starts saving `link` into `dir`. `wake` is called whenever there is news.
    pub(crate) fn start(id: u32, link: &str, dir: &Path, wake: Option<rune::Waker>) -> Download {
        let (tx, rx) = channel();
        let child = Arc::new(Mutex::new(None));
        let shared = child.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let (link_owned, dir) = (link.to_owned(), dir.to_owned());
        std::thread::Builder::new()
            .name("voidreel-download".into())
            .spawn(move || run(&link_owned, &dir, &tx, &shared, &flag, wake))
            .ok();
        Download {
            id,
            title: crate::links::title_of(link),
            percent: 0.0,
            detail: t("Starting…").into(),
            state: State::Running,
            play_when_done: false,
            events: rx,
            child,
            cancelled,
        }
    }

    /// Takes in what the download reported since last time. Returns whether anything changed.
    pub(crate) fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.events.try_recv() {
            changed = true;
            match event {
                Event::Title(t) => self.title = t,
                Event::Progress {
                    percent,
                    speed,
                    eta,
                } => {
                    self.percent = percent;
                    self.detail = progress_detail(percent, &speed, &eta);
                }
                Event::Note(note) => self.detail = note,
                Event::Done(path) => {
                    self.percent = 100.0;
                    self.state = State::Done(path);
                }
                Event::Failed(why) => {
                    if self.state == State::Running {
                        let why = if why == NO_FORMAT {
                            t("That link has no video voidreel can play.").to_owned()
                        } else {
                            why
                        };
                        self.state = State::Failed(why);
                    }
                }
            }
        }
        changed
    }

    /// Stops the download.
    pub(crate) fn cancel(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        if let Ok(mut child) = self.child.lock()
            && let Some(c) = child.as_mut()
        {
            let _ = c.kill();
        }
        if self.state == State::Running {
            self.state = State::Failed(t("Cancelled").into());
        }
    }
}

fn progress_detail(percent: f32, speed: &str, eta: &str) -> String {
    let mut parts = vec![format!("{percent:.0}%")];
    if !speed.is_empty() && !speed.contains(t("Unknown")) && speed != "NA" {
        parts.push(speed.to_owned());
    }
    if !eta.is_empty() && !eta.contains(t("Unknown")) && eta != "NA" {
        parts.push(tf("{time} left", &[("time", &eta)]));
    }
    parts.join(" · ")
}

/// How yt-dlp is asked for a video.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    /// FFmpeg is installed: the best streams, joined by yt-dlp.
    Merge,
    /// H.264 video and AAC sound as two files, joined by voidreel (YouTube and most big sites).
    Separate,
    /// One file that already has both (sites that offer one).
    Single,
}

/// The arguments for yt-dlp, saving into `dir`.
fn args(link: &str, dir: &Path, mode: Mode) -> Vec<String> {
    let name = if mode == Mode::Separate {
        "%(title).120B [%(id)s].f%(format_id)s.%(ext)s"
    } else {
        "%(title).120B [%(id)s].%(ext)s"
    };
    let mut a: Vec<String> = [
        "--no-playlist",
        "--newline",
        "--progress",
        "--quiet",
        "--no-warnings",
        "--no-simulate",
        "--encoding",
        "utf-8",
        "--restrict-filenames",
        "--windows-filenames",
        "--no-mtime",
        "--progress-template",
        "download:VRPROG %(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s",
        "--print",
        "before_dl:VRTITLE %(title)s",
        "--print",
        "after_move:VRFILE %(filepath)s",
        "-o",
        name,
    ]
    .map(String::from)
    .to_vec();
    let format: &[&str] = match mode {
        Mode::Merge => &[
            "-f",
            "bv*[ext=mp4]+ba[ext=m4a]/bv*+ba/b",
            "--merge-output-format",
            "mp4",
        ],
        // Two downloads, video then sound; Windows plays H.264 and AAC everywhere.
        Mode::Separate => &["-f", "bv*[ext=mp4][vcodec^=avc1],ba[ext=m4a]"],
        Mode::Single => &[
            "-f",
            "b[ext=mp4][vcodec!=none][acodec!=none]/b[vcodec!=none][acodec!=none]",
        ],
    };
    a.extend(format.iter().map(|s| (*s).to_owned()));
    a.push("-P".into());
    a.push(dir.to_string_lossy().into_owned());
    a.push("--".into());
    a.push(link.to_owned());
    a
}

/// What a failed attempt says when the site had no format of the kind asked for.
pub(crate) const NO_FORMAT: &str = "no-format";

/// The joined file's path for the parts `…[id].f137.mp4` and `…[id].f140.m4a`: `…[id].mp4`.
fn joined_path(part: &Path) -> PathBuf {
    let stem = part
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = match stem.rsplit_once(".f") {
        Some((base, id))
            if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') =>
        {
            base
        }
        _ => &stem,
    };
    part.with_file_name(format!("{base}.mp4"))
}

/// Reads one line of yt-dlp's output into an event.
pub(crate) fn parse(line: &str) -> Option<Event> {
    let line = line.trim();
    if let Some(rest) = line.strip_prefix("VRTITLE ") {
        return Some(Event::Title(rest.trim().to_owned()));
    }
    if let Some(rest) = line.strip_prefix("VRFILE ") {
        return Some(Event::Done(PathBuf::from(rest.trim())));
    }
    if let Some(rest) = line.strip_prefix("VRPROG ") {
        let mut parts = rest.split('|').map(str::trim);
        let percent = parts
            .next()?
            .trim_end_matches('%')
            .trim()
            .parse::<f32>()
            .ok()?;
        let speed = parts.next().unwrap_or("").to_owned();
        let eta = parts.next().unwrap_or("").to_owned();
        return Some(Event::Progress {
            percent,
            speed,
            eta,
        });
    }
    line.strip_prefix("ERROR:").map(|e| e.trim()).map(|e| {
        if e.contains("Requested format is not available") {
            Event::Failed(NO_FORMAT.into())
        } else {
            Event::Failed(e.chars().take(200).collect())
        }
    })
}

fn run(
    link: &str,
    dir: &Path,
    tx: &Sender<Event>,
    child: &Mutex<Option<Child>>,
    cancelled: &AtomicBool,
    wake: Option<rune::Waker>,
) {
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        if let Some(w) = &wake {
            w();
        }
    });
    let send = |e: Event| {
        let _ = tx.send(e);
        wake();
    };
    if let Err(e) = std::fs::create_dir_all(dir) {
        send(Event::Failed(format!(
            "Couldn't make {}: {e}",
            dir.display()
        )));
        return;
    }
    let modes: &[Mode] = if have_ffmpeg() {
        &[Mode::Merge]
    } else {
        &[Mode::Separate, Mode::Single]
    };
    let mut why = String::new();
    // Sites change often and an old yt-dlp stops working with them: when a download fails on
    // voidreel's own copy, update it once and try again.
    for round in 0..2 {
        for &mode in modes {
            match attempt(link, dir, mode, tx, child, &wake) {
                Ok(files) => {
                    let done = if mode == Mode::Separate {
                        finish_separate(&files)
                    } else {
                        files
                            .into_iter()
                            .next_back()
                            .ok_or_else(|| t("The download stopped.").to_owned())
                    };
                    match done {
                        Ok(path) => send(Event::Done(path)),
                        Err(e) => send(Event::Failed(e)),
                    }
                    return;
                }
                Err(e) => why = e,
            }
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            if why != NO_FORMAT {
                break;
            }
        }
        if round > 0 || why == NO_FORMAT || !uses_own_ytdlp() {
            break;
        }
        send(Event::Note(t("Updating yt-dlp…").into()));
        if !matches!(refresh_ytdlp(true), Ok(true)) || cancelled.load(Ordering::Relaxed) {
            break;
        }
    }
    send(Event::Failed(if why.is_empty() {
        t("The download stopped.").into()
    } else {
        why
    }));
}

/// Joins the video and sound parts of a separate download, then removes the parts.
fn finish_separate(files: &[PathBuf]) -> Result<PathBuf, String> {
    match files {
        [one] => Ok(one.clone()),
        [video, audio] => {
            let out = joined_path(video);
            crate::mp4mux::join(video, audio, &out)
                .map_err(|e| format!("Couldn't join the picture and sound: {e}"))?;
            let _ = std::fs::remove_file(video);
            let _ = std::fs::remove_file(audio);
            Ok(out)
        }
        _ => Err(t("The download stopped.").into()),
    }
}

/// Runs yt-dlp once. Returns the files it saved, or why it failed.
fn attempt(
    link: &str,
    dir: &Path,
    mode: Mode,
    tx: &Sender<Event>,
    child: &Mutex<Option<Child>>,
    wake: &Arc<dyn Fn() + Send + Sync>,
) -> Result<Vec<PathBuf>, String> {
    let spawned = quiet(ytdlp())
        .args(args(link, dir, mode))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut process = match spawned {
        Ok(p) => p,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(t("Sites like YouTube need yt-dlp. Use Get the download tools in the link window (Ctrl+U).").into());
        }
        Err(e) => return Err(format!("Couldn't run yt-dlp: {e}")),
    };
    let (stdout, stderr) = (process.stdout.take(), process.stderr.take());
    if let Ok(mut c) = child.lock() {
        *c = Some(process);
    }
    // Both pipes feed one channel, read here so saved files can be collected.
    let (ltx, lrx) = channel::<Event>();
    let reader = |pipe: Box<dyn Read + Send>, ltx: Sender<Event>| {
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if let Some(e) = parse(&line) {
                    let _ = ltx.send(e);
                }
            }
        })
    };
    let threads: Vec<_> = [
        stdout.map(|p| reader(Box::new(p), ltx.clone())),
        stderr.map(|p| reader(Box::new(p), ltx.clone())),
    ]
    .into_iter()
    .flatten()
    .collect();
    drop(ltx);
    let parts = if mode == Mode::Separate { 2.0 } else { 1.0 };
    let (mut files, mut error) = (Vec::new(), String::new());
    for event in lrx {
        match event {
            Event::Done(path) => files.push(path),
            Event::Failed(why) => error = why,
            Event::Progress {
                percent,
                speed,
                eta,
            } => {
                let done = files.len().min(1) as f32;
                let _ = tx.send(Event::Progress {
                    percent: (done * 100.0 + percent) / parts,
                    speed,
                    eta,
                });
                wake();
            }
            other => {
                let _ = tx.send(other);
                wake();
            }
        }
    }
    for t in threads {
        let _ = t.join();
    }
    let status = child
        .lock()
        .ok()
        .and_then(|mut c| c.take().map(|mut p| p.wait()));
    if matches!(status, Some(Ok(s)) if s.success()) && !files.is_empty() {
        Ok(files)
    } else {
        for f in &files {
            let _ = std::fs::remove_file(f);
        }
        Err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_progress_title_file_and_errors() {
        assert_eq!(
            parse("VRPROG  42.3%|  3.10MiB/s|00:12"),
            Some(Event::Progress {
                percent: 42.3,
                speed: "3.10MiB/s".into(),
                eta: "00:12".into()
            })
        );
        assert_eq!(
            parse("VRTITLE A cat video"),
            Some(Event::Title("A cat video".into()))
        );
        assert_eq!(
            parse("VRFILE C:\\Users\\me\\Downloads\\voidreel\\cat [x1].mp4"),
            Some(Event::Done(PathBuf::from(
                "C:\\Users\\me\\Downloads\\voidreel\\cat [x1].mp4"
            )))
        );
        assert_eq!(
            parse("ERROR: Unsupported URL"),
            Some(Event::Failed("Unsupported URL".into()))
        );
        assert_eq!(parse("[youtube] something"), None);
    }

    #[test]
    fn progress_reads_well() {
        assert_eq!(
            progress_detail(42.0, "3.1MiB/s", "00:12"),
            "42% · 3.1MiB/s · 00:12 left"
        );
        assert_eq!(progress_detail(5.0, "Unknown B/s", "Unknown"), "5%");
    }

    #[test]
    fn asks_for_one_video_into_the_folder() {
        let a = args("https://youtu.be/x", Path::new("C:\\d"), Mode::Separate);
        assert!(a.contains(&"--no-playlist".to_owned()));
        assert_eq!(
            a[a.len() - 3..],
            ["C:\\d".to_owned(), "--".into(), "https://youtu.be/x".into()]
        );
        assert!(
            args("https://youtu.be/x", Path::new("C:\\d"), Mode::Merge)
                .contains(&"--merge-output-format".to_owned())
        );
        // Separate parts carry their format id, so both can be found and joined.
        assert!(a.iter().any(|x| x.contains(".f%(format_id)s.")));
    }

    #[test]
    fn names_the_joined_file_after_its_parts() {
        let part = Path::new("C:\\d\\Me_at_the_zoo [jNQXAC9IVRw].f134.mp4");
        assert_eq!(
            joined_path(part),
            Path::new("C:\\d\\Me_at_the_zoo [jNQXAC9IVRw].mp4")
        );
        let odd = Path::new("C:\\d\\a.final cut [x].f140-drc.m4a");
        assert_eq!(joined_path(odd), Path::new("C:\\d\\a.final cut [x].mp4"));
    }

    #[test]
    fn finds_yt_dlp_exe_in_the_published_checksums() {
        let exe = "a".repeat(64);
        let sums = format!(
            "{}  yt-dlp\n{}  yt-dlp.exe\n{}  yt-dlp_x86.exe\n",
            "b".repeat(64),
            exe.to_uppercase(),
            "c".repeat(64)
        );
        assert_eq!(listed_hash(&sums, "yt-dlp.exe"), Some(exe));
        assert_eq!(listed_hash(&sums, "yt-dlp_linux"), None);
        // Binary-mode markers and stray whitespace still match; short or non-hex hashes don't.
        assert!(listed_hash(&format!(" {} *yt-dlp.exe\r", "d".repeat(64)), "yt-dlp.exe").is_some());
        assert_eq!(listed_hash("abc  yt-dlp.exe", "yt-dlp.exe"), None);
        assert_eq!(
            listed_hash(&format!("{}  yt-dlp.exe", "z".repeat(64)), "yt-dlp.exe"),
            None
        );
    }

    /// Run with `RUNE_DIRS_ROOT` set to a scratch folder so it doesn't touch the real copy.
    #[test]
    #[ignore = "downloads yt-dlp from GitHub; set RUNE_DIRS_ROOT to a scratch folder"]
    fn fetches_verifies_and_refreshes_yt_dlp() {
        assert!(
            std::env::var_os("RUNE_DIRS_ROOT").is_some(),
            "set RUNE_DIRS_ROOT"
        );
        let own = own_ytdlp().unwrap();
        let _ = std::fs::remove_file(&own);
        fetch_ytdlp().unwrap();
        assert!(have_ytdlp());
        // Current and checked just now: nothing to do, even when forced.
        assert_eq!(refresh_ytdlp(false), Ok(false));
        assert_eq!(refresh_ytdlp(true), Ok(false));
        // A copy that no longer matches the latest release is replaced and verified again.
        let mut bytes = std::fs::read(&own).unwrap();
        bytes.extend_from_slice(b"stale");
        std::fs::write(&own, bytes).unwrap();
        assert_eq!(refresh_ytdlp(true), Ok(true));
        assert_eq!(sha256_file(&own).unwrap(), latest_ytdlp_hash().unwrap());
    }

    #[test]
    fn hashes_files_with_sha256() {
        let file = std::env::temp_dir().join(format!("voidreel-sha-{}.txt", std::process::id()));
        std::fs::write(&file, b"abc").unwrap();
        let hash = sha256_file(&file).unwrap();
        let _ = std::fs::remove_file(&file);
        assert_eq!(
            hash,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
