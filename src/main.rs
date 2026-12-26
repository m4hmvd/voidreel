#![deny(unsafe_code)] // allowed only in `window.rs`, for the Win32 calls Rune lacks
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod crash;
#[cfg(windows)]
mod default_app;
mod download;
mod i18n;
mod library;
mod links;
mod mp4mux;
mod picture;
mod playback;
mod playlist;
mod queue;
mod setup;
mod subs;
mod theme;
mod themes;
mod tracks;
mod ui;
mod update;
mod window;

use crate::i18n::{t, tf};
use queue::Repeat;
use rune::{
    App, AppSpec, ColorScheme, FileDialogOptions, Image, ImageCache, Key, KeyEvent, MediaKey,
    Player, PlayerState, TextEdit, ThumbnailPrecision, Thumbnails, Tx, Waker, prefs::Prefs,
};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

pub(crate) const APP_ID: &str = "voidreel";
const DEFAULT_VOLUME: f32 = 0.8;
pub(crate) const RATES: &[f32] = &[0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0, 4.0];
pub(crate) const SUB_SIZES: &[(f32, &str)] = &[(0.8, "S"), (1.0, "M"), (1.3, "L"), (1.7, "XL")];
const PREVIEW_FRAMES: usize = 100;
const RECENT_MAX: usize = 8;
const RESUME_MAX: usize = 300;
/// The voidreel mark (film blades around a play triangle), white on transparency, with an amber
/// triangle variant for active states, and a small copy for the wordmark.
const LOGO: &[u8] = include_bytes!("../assets/logo.png");
const LOGO_ACTIVE: &[u8] = include_bytes!("../assets/logo-active.png");
const LOGO_MARK: &[u8] = include_bytes!("../assets/logo-mark.png");

/// How the picture fills the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Fit {
    /// The whole picture, letterboxed.
    #[default]
    Contain,
    Fill,
    Stretch,
    Wide,
    Classic,
    Scope,
}

impl Fit {
    pub(crate) const ALL: [Fit; 6] = [
        Fit::Contain,
        Fit::Fill,
        Fit::Stretch,
        Fit::Wide,
        Fit::Classic,
        Fit::Scope,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Fit::Contain => t("Fit"),
            Fit::Fill => t("Fill"),
            Fit::Stretch => t("Stretch"),
            Fit::Wide => "16:9",
            Fit::Classic => "4:3",
            Fit::Scope => "21:9",
        }
    }

    /// A forced width-to-height ratio, for the modes that override the video's own.
    pub(crate) fn ratio(self) -> Option<f32> {
        match self {
            Fit::Wide => Some(16.0 / 9.0),
            Fit::Classic => Some(4.0 / 3.0),
            Fit::Scope => Some(21.0 / 9.0),
            _ => None,
        }
    }

    fn next(self) -> Self {
        let at = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    Speed,
    Subtitles,
    Picture,
    /// Colour adjustments, reached from the Picture menu.
    Adjust,
    /// Go to a time, and the bookmarks of the open video.
    Marks,
}

/// When the sleep timer pauses playback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Sleep {
    /// At this moment (on the app's clock), after a fade; set for this many minutes.
    At(f64, u32),
    /// When the open video ends, instead of going on to the next.
    EndOfVideo,
}

/// The sleep timer's choices in minutes; `None` is "end of this video".
pub(crate) const SLEEP_CHOICES: &[Option<u32>] = &[Some(15), Some(30), Some(60), None];
/// How long the sound fades out before the sleep timer pauses.
const SLEEP_FADE: f64 = 10.0;
/// Bookmarks kept for at most this many videos.
const BOOKMARKS_MAX: usize = 500;

/// The sections of the settings window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    #[default]
    Appearance,
    Playback,
    Subtitles,
    Library,
    Shortcuts,
    About,
}

impl SettingsTab {
    pub(crate) const ALL: [SettingsTab; 6] = [
        SettingsTab::Appearance,
        SettingsTab::Playback,
        SettingsTab::Subtitles,
        SettingsTab::Library,
        SettingsTab::Shortcuts,
        SettingsTab::About,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            SettingsTab::Appearance => t("Appearance"),
            SettingsTab::Playback => t("Playback"),
            SettingsTab::Subtitles => t("Subtitles"),
            SettingsTab::Library => t("Library"),
            SettingsTab::Shortcuts => t("Shortcuts"),
            SettingsTab::About => t("About"),
        }
    }
}

pub(crate) const SKIP_CHOICES: &[f64] = &[5.0, 10.0, 15.0, 30.0];

pub(crate) struct SubTrack {
    pub id: u64,
    pub label: String,
    pub cues: Vec<subs::Cue>,
}

struct State {
    player: Option<Player>,
    waker: Option<Waker>,
    /// Videos being saved from links, newest last.
    downloads: Vec<download::Download>,
    next_download: u32,
    /// Where downloads go, when the user picked a folder.
    download_dir: Option<PathBuf>,
    /// Whether yt-dlp can run: `None` until checked.
    ytdlp_ready: Option<bool>,
    /// A yt-dlp check or fetch in flight.
    ytdlp_job: Option<mpsc::Receiver<Result<(), String>>>,
    /// Whether voidreel looks for a newer version of itself once a day.
    check_updates: bool,
    /// A newer voidreel that's out, by version ("0.1.1").
    update_available: Option<String>,
    update_job: Option<mpsc::Receiver<Option<String>>>,
    /// Whether the running check was asked for with Check now, so its answer is always said.
    pub(crate) update_asked: bool,
    /// The interface language, or `None` to follow Windows.
    lang: Option<i18n::Lang>,
    prefs: Prefs,
    message: Option<&'static str>,
    volume: f32,
    muted: bool,
    rate: f32,
    fit: Fit,
    scrub: Option<f64>,
    last_frame: Option<(PlayerState, u64)>,
    new_title: Option<String>,
    dropping: bool,
    now: f64,
    show_until: f64,
    over_controls: bool,
    controls_focused: bool,
    /// The open video's path and file name, shown in the transport.
    path: Option<PathBuf>,
    name: Option<String>,
    /// The play queue and the position of the open video in it.
    queue: Vec<PathBuf>,
    index: usize,
    repeat: Repeat,
    shuffle: bool,
    show_queue: bool,
    show_info: bool,
    /// The library page, its search field and the watched-folders popover.
    library: library::Library,
    search: TextEdit,
    show_library: bool,
    show_folders: bool,
    /// Saved resume points by `resume_key`, mirrored from the settings file.
    resume: BTreeMap<String, f64>,
    /// Appearance and behaviour chosen in Settings.
    theme_id: String,
    mode: theme::Mode,
    settings_open: bool,
    settings_tab: SettingsTab,
    settings_search: TextEdit,
    /// The Open link dialog, what is typed in it, and a link being resolved by yt-dlp.
    link_open: bool,
    link_input: TextEdit,
    link_job: Option<mpsc::Receiver<(String, Result<links::Resolved, String>)>>,
    /// Page links already resolved: link -> (playable address, title).
    links: HashMap<String, (String, String)>,
    resume_enabled: bool,
    autoplay: bool,
    stay_awake: bool,
    /// Keep the window above other windows.
    on_top: bool,
    /// The window's size before the mini player shrank it, while it is shown.
    mini: Option<(f32, f32)>,
    /// Whether a saved "on top" has reached the window yet (it doesn't exist at start).
    top_applied: bool,
    /// The window's size, as the last frame saw it.
    window_size: std::cell::Cell<(f32, f32)>,
    skip_secs: f64,
    auto_subs: bool,
    menu: Option<Menu>,
    recent: Vec<String>,
    /// Where to continue the open video once its length is known.
    resume_at: Option<f64>,
    last_saved: f64,
    subs: Vec<SubTrack>,
    sub_delay: f64,
    /// The open video's audio tracks (read in the background), the one playing, and how late
    /// its sound plays.
    audio_tracks: Vec<rune::media::video::AudioTrack>,
    audio_track: usize,
    audio_delay: f64,
    /// The language of the audio track last picked: videos with a track in it play that one.
    audio_language: Option<String>,
    tracks_job: Option<mpsc::Receiver<(PathBuf, Vec<rune::media::video::AudioTrack>)>>,
    sub_size: f32,
    /// A-B loop points.
    loop_a: Option<f64>,
    loop_b: Option<f64>,
    /// Frames along the timeline for the hover preview, decoded on first hover.
    preview: Option<Thumbnails>,
    hover: Option<f32>,
    /// A full-size frame being decoded for "Save frame", and the save running in the background.
    shot: Option<(Thumbnails, PathBuf)>,
    saved: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    toast: Option<(String, f64)>,
    keep_awake: bool,
    images: Option<ImageCache>,
    logo: Option<Image>,
    logo_active: Option<Image>,
    mark: Option<Image>,
    /// Colour adjustments, kept from video to video until reset.
    adjust: picture::Adjust,
    /// Turn, mirror, zoom and pan of the open video.
    view: picture::View,
    sleep: Option<Sleep>,
    /// Bookmarked times per video (by `resume_key`), in order.
    bookmarks: BTreeMap<String, Vec<f64>>,
    goto_input: TextEdit,
    /// Sound outputs to choose from (id, name), read when the Playback settings open.
    outputs: Vec<(String, String)>,
    /// The chosen sound output; `None` follows the system default.
    output_device: Option<String>,
    /// A queue row being dragged: where it was and where it would go.
    queue_drag: Option<(usize, usize)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            player: None,
            waker: None,
            downloads: Vec::new(),
            next_download: 0,
            download_dir: None,
            ytdlp_ready: None,
            ytdlp_job: None,
            check_updates: true,
            update_available: None,
            update_job: None,
            update_asked: false,
            lang: None,
            prefs: Prefs::memory(),
            message: None,
            volume: DEFAULT_VOLUME,
            muted: false,
            rate: 1.0,
            fit: Fit::Contain,
            scrub: None,
            last_frame: None,
            new_title: None,
            dropping: false,
            now: 0.0,
            show_until: 0.0,
            over_controls: false,
            controls_focused: false,
            path: None,
            name: None,
            queue: Vec::new(),
            index: 0,
            repeat: Repeat::Off,
            shuffle: false,
            show_queue: false,
            show_info: false,
            library: library::Library::default(),
            search: TextEdit::default(),
            show_library: false,
            show_folders: false,
            resume: BTreeMap::new(),
            theme_id: theme::DEFAULT_THEME.to_owned(),
            mode: theme::Mode::System,
            settings_open: false,
            settings_tab: SettingsTab::Appearance,
            settings_search: TextEdit::default(),
            link_open: false,
            link_input: TextEdit::default(),
            link_job: None,
            links: HashMap::new(),
            resume_enabled: true,
            autoplay: true,
            stay_awake: true,
            on_top: false,
            mini: None,
            top_applied: false,
            window_size: std::cell::Cell::new((960.0, 600.0)),
            skip_secs: 5.0,
            auto_subs: true,
            menu: None,
            recent: Vec::new(),
            resume_at: None,
            last_saved: 0.0,
            subs: Vec::new(),
            sub_delay: 0.0,
            audio_tracks: Vec::new(),
            audio_track: 0,
            audio_delay: 0.0,
            audio_language: None,
            tracks_job: None,
            sub_size: 1.0,
            loop_a: None,
            loop_b: None,
            preview: None,
            hover: None,
            shot: None,
            saved: None,
            toast: None,
            keep_awake: false,
            images: None,
            logo: None,
            logo_active: None,
            mark: None,
            adjust: picture::Adjust::default(),
            view: picture::View::default(),
            sleep: None,
            bookmarks: BTreeMap::new(),
            goto_input: TextEdit::default(),
            outputs: Vec::new(),
            output_device: None,
            queue_drag: None,
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

impl State {
    /// Settings saved by an earlier run.
    fn load_prefs(&mut self, prefs: Prefs) {
        self.volume = prefs
            .get::<f32>("volume")
            .unwrap_or(DEFAULT_VOLUME)
            .clamp(0.0, 1.0);
        self.muted = prefs.get("muted").unwrap_or(false);
        self.sub_size = prefs.get("sub_size").unwrap_or(1.0);
        self.repeat = Repeat::from_code(prefs.get("repeat").unwrap_or(0));
        self.shuffle = prefs.get("shuffle").unwrap_or(false);
        self.recent = prefs.get("recent").unwrap_or_default();
        self.resume = prefs.get("resume").unwrap_or_default();
        self.theme_id = prefs
            .get::<String>("theme")
            .filter(|id| theme::THEMES.iter().any(|t| t.id == id))
            .unwrap_or_else(|| theme::DEFAULT_THEME.to_owned());
        self.mode = theme::Mode::from_code(prefs.get("mode").unwrap_or(0));
        self.resume_enabled = prefs.get("resume_enabled").unwrap_or(true);
        self.autoplay = prefs.get("autoplay").unwrap_or(true);
        self.stay_awake = prefs.get("stay_awake").unwrap_or(true);
        self.on_top = prefs.get("on_top").unwrap_or(false);
        self.download_dir = prefs.get::<String>("download_dir").map(PathBuf::from);
        self.lang = prefs
            .get::<String>("lang")
            .and_then(|c| i18n::Lang::from_tag(&c));
        self.skip_secs = prefs
            .get::<f64>("skip_secs")
            .filter(|s| SKIP_CHOICES.contains(s))
            .unwrap_or(5.0);
        self.auto_subs = prefs.get("auto_subs").unwrap_or(true);
        self.check_updates = prefs.get("check_updates").unwrap_or(true);
        self.update_available = prefs
            .get::<String>("update_latest")
            .filter(|v| self.check_updates && update::is_newer(v, update::CURRENT));
        let folders: Vec<String> = prefs.get("library_folders").unwrap_or_default();
        self.library.folders = folders.into_iter().map(PathBuf::from).collect();
        self.library.sort = library::Sort::from_code(prefs.get("library_sort").unwrap_or(0));
        self.library.view = library::View::from_code(prefs.get("library_view").unwrap_or(0));
        self.bookmarks = prefs.get("bookmarks").unwrap_or_default();
        self.audio_language = prefs
            .get::<String>("audio_language")
            .filter(|l| !l.is_empty());
        self.output_device = prefs
            .get::<String>("output_device")
            .filter(|d| !d.is_empty());
        self.prefs = prefs;
    }

    fn save<T: rune::prefs::ToPrefsValue + ?Sized>(&mut self, key: &str, value: &T) {
        // A settings file that can't be written only costs the next launch its settings.
        let _ = self.prefs.set(key, value);
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), self.now + 2.5));
    }

    fn show_controls(&mut self) {
        self.show_until = self.now + 2.5;
    }

    /// Replaces the queue with `paths` (folders expand to their videos) and plays the first.
    fn open_all(&mut self, paths: Vec<PathBuf>) {
        let (subtitles, rest): (Vec<PathBuf>, Vec<PathBuf>) =
            paths.into_iter().partition(|p| queue::is_subtitle(p));
        let mut lists = 0;
        let rest: Vec<PathBuf> = rest
            .into_iter()
            .flat_map(|p| {
                if !playlist::is_playlist(&p) {
                    return vec![p];
                }
                lists += 1;
                playlist::read(&p).unwrap_or_default()
            })
            .collect();
        if lists > 0 && rest.is_empty() {
            self.toast(t("That playlist has no videos voidreel can find."));
            return;
        }
        if rest.is_empty() {
            for sub in subtitles {
                self.add_subtitles(&sub, true);
            }
            return;
        }
        self.queue = queue::expand(&rest);
        if self.queue.is_empty() {
            self.clear();
            self.message = Some(t("That folder has no videos voidreel can play."));
            return;
        }
        self.play_index(0);
        for sub in subtitles {
            self.add_subtitles(&sub, true);
        }
    }

    fn open(&mut self, path: PathBuf) {
        self.open_all(vec![path]);
    }

    fn play_index(&mut self, index: usize) {
        let Some(path) = self.queue.get(index).cloned() else {
            return;
        };
        self.index = index;
        self.clear();
        self.show_controls();
        let link = links::link_of(&path);
        if link.is_none() && !path.is_file() {
            self.message = Some(t("Check that the file still exists and you can read it."));
            return;
        }
        if let Some(link) = &link
            && !links::is_direct(link)
            && !self.links.contains_key(link)
        {
            self.name = Some(links::title_of(link));
            self.resolve_link(link.clone());
            return;
        }
        let (name, player) = match &link {
            Some(link) => {
                let (direct, title) = self
                    .links
                    .get(link)
                    .cloned()
                    .unwrap_or_else(|| (link.clone(), links::title_of(link)));
                (title, Player::url(direct))
            }
            None => (file_name(&path), Player::file(&path)),
        };
        self.new_title = Some(format!("{name} — voidreel"));
        self.name = Some(name);
        self.configure(&player);
        player.play();
        self.player = Some(player);
        self.resume_at = self
            .resume_enabled
            .then(|| self.resume.get(&resume_key(&path)).copied())
            .flatten();
        self.show_library = false;
        self.show_folders = false;
        self.path = Some(path.clone());
        self.remember(&path);
        if link.is_none() {
            self.find_subtitles(&path);
            self.read_tracks(path);
        }
    }

    /// Gives a new player the chosen sound settings.
    fn configure(&self, player: &Player) {
        player.set_volume(self.volume);
        player.set_muted(self.muted);
        player.set_rate(self.rate);
        player.set_audio_track(self.audio_track);
        player.set_audio_delay(self.audio_delay);
        if Player::supports_output_device() {
            player.set_output_device(self.live_output().as_deref());
        }
        if let Some(waker) = &self.waker {
            player.set_waker(waker.clone());
        }
    }

    /// Reads the video's audio tracks in the background (`receive_tracks`).
    fn read_tracks(&mut self, path: PathBuf) {
        let (tx, rx) = mpsc::channel();
        let waker = self.waker.clone();
        std::thread::Builder::new()
            .name("voidreel-tracks".into())
            .spawn(move || {
                let tracks = rune::media::video::audio_tracks(path.as_path()).unwrap_or_default();
                let _ = tx.send((path, tracks));
                if let Some(w) = waker {
                    w();
                }
            })
            .ok();
        self.tracks_job = Some(rx);
    }

    /// Takes in the open video's audio tracks, and switches to the remembered language's.
    fn receive_tracks(&mut self) -> bool {
        let Some(rx) = &self.tracks_job else {
            return false;
        };
        let Ok((path, tracks)) = rx.try_recv() else {
            return false;
        };
        self.tracks_job = None;
        if self.path.as_ref() != Some(&path) {
            return false;
        }
        let want = tracks::preferred(&tracks, self.audio_language.as_deref());
        self.audio_tracks = tracks;
        if want != self.audio_track {
            self.reopen_with_track(want);
        }
        true
    }

    /// Plays the `at`-th audio track, and remembers its language for other videos.
    pub(crate) fn choose_audio_track(&mut self, at: usize) {
        let Some(track) = self.audio_tracks.get(at) else {
            return;
        };
        let label = tracks::label(at, track);
        if let Some(language) = tracks::language(track) {
            self.save("audio_language", &language);
            self.audio_language = Some(language);
        }
        if at != self.audio_track {
            self.reopen_with_track(at);
        }
        self.toast(tf("Audio: {name}", &[("name", &label)]));
    }

    /// Opens the video again on another audio track, at the same moment, playing or paused as
    /// it was, with its subtitles.
    fn reopen_with_track(&mut self, at: usize) {
        self.audio_track = at;
        let (Some(path), Some(old)) = (self.path.clone(), self.player.take()) else {
            return;
        };
        let time = old.time();
        let playing = old.is_playing();
        let active = old.active_text_track();
        old.pause();
        let player = match links::link_of(&path) {
            Some(link) => Player::url(
                self.links
                    .get(&link)
                    .map_or_else(|| link.clone(), |(direct, _)| direct.clone()),
            ),
            None => Player::file(&path),
        };
        self.configure(&player);
        if time > 0.0 {
            player.seek(time);
        }
        let mut chosen = None;
        for track in &mut self.subs {
            let id = player.add_text_track_webvtt(
                &subs::to_vtt(&track.cues, self.sub_delay),
                "und",
                Some(&track.label),
            );
            if let Some(id) = id {
                if active == Some(track.id) {
                    chosen = Some(id);
                }
                track.id = id;
            }
        }
        player.select_text_track(chosen);
        if playing {
            player.play();
        } else {
            player.pause();
        }
        self.player = Some(player);
        self.last_frame = None;
    }

    /// Moves the sound `steps` of 50 ms later (negative: earlier).
    pub(crate) fn nudge_audio_delay(&mut self, steps: i32) {
        self.set_audio_delay(tracks::step_delay(self.audio_delay, steps));
    }

    pub(crate) fn set_audio_delay(&mut self, delay: f64) {
        self.audio_delay = delay;
        if let Some(p) = &self.player {
            p.set_audio_delay(delay);
        }
        self.toast(tf("Sound delay {d}", &[("d", &tracks::delay_label(delay))]));
    }

    /// Plays a link: at once when it points at a video, else after yt-dlp has found the video
    /// on its page (in the background). Remembered page links play again without yt-dlp.
    pub(crate) fn open_link(&mut self, text: &str) {
        let link = text.trim().to_owned();
        if !links::is_link(&link) {
            self.toast(t(
                "That isn't a link. Links start with http:// or https://.",
            ));
            return;
        }
        self.link_open = false;
        self.link_input = TextEdit::default();
        if links::is_direct(&link) || self.links.contains_key(&link) {
            self.play_link(link);
            return;
        }
        self.resolve_link(link);
    }

    /// Asks yt-dlp, in the background, for the video on a page.
    fn resolve_link(&mut self, link: String) {
        let (tx, rx) = mpsc::channel();
        let waker = self.waker.clone();
        std::thread::Builder::new()
            .name("voidreel-link".into())
            .spawn(move || {
                let answer = links::resolve(&link);
                let _ = tx.send((link, answer));
                if let Some(w) = waker {
                    w();
                }
            })
            .ok();
        self.link_job = Some(rx);
        self.toast(t("Finding the video on that page…"));
    }

    fn play_link(&mut self, link: String) {
        // A page link from a playlist keeps its place in the queue.
        if self
            .queue
            .get(self.index)
            .and_then(|p| links::link_of(p))
            .is_some_and(|l| l == link)
        {
            self.show_settings_off();
            self.play_index(self.index);
            return;
        }
        self.queue = vec![PathBuf::from(link)];
        self.show_settings_off();
        self.play_index(0);
    }

    fn show_settings_off(&mut self) {
        self.settings_open = false;
        self.show_library = false;
    }

    /// The folder downloads go to.
    pub(crate) fn download_folder(&self) -> Option<PathBuf> {
        self.download_dir.clone().or_else(download::default_dir)
    }

    /// Saves the video at a link to the download folder.
    pub(crate) fn download_link(&mut self, text: &str) {
        let link = text.trim().to_owned();
        if !links::is_link(&link) {
            self.toast(t(
                "That isn't a link. Links start with http:// or https://.",
            ));
            return;
        }
        let Some(dir) = self.download_folder() else {
            self.toast(t(
                "There's no folder to save downloads in. Pick one in Settings › Library.",
            ));
            return;
        };
        self.link_open = false;
        self.link_input = TextEdit::default();
        self.next_download += 1;
        let job = download::Download::start(self.next_download, &link, &dir, self.waker.clone());
        self.downloads.push(job);
        self.toast(t("Downloading…"));
    }

    /// Takes in news from downloads. Returns whether anything changed.
    fn poll_downloads(&mut self) -> bool {
        let mut changed = false;
        let mut finished = Vec::new();
        for d in &mut self.downloads {
            let was_running = d.state == download::State::Running;
            if d.poll() {
                changed = true;
                if was_running && let download::State::Done(_) = d.state {
                    finished.push((d.id, d.title.clone(), d.play_when_done));
                }
            }
        }
        for (id, title, play) in finished {
            if play {
                self.play_download(id);
            } else {
                self.toast(tf("Saved “{title}”", &[("title", &title)]));
            }
        }
        changed
    }

    pub(crate) fn cancel_download(&mut self, id: u32) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            d.cancel();
        }
    }

    pub(crate) fn dismiss_download(&mut self, id: u32) {
        self.downloads
            .retain(|d| d.id != id || d.state == download::State::Running);
    }

    pub(crate) fn play_download(&mut self, id: u32) {
        let Some(path) = self
            .downloads
            .iter()
            .find(|d| d.id == id)
            .and_then(|d| match &d.state {
                download::State::Done(p) => Some(p.clone()),
                _ => None,
            })
        else {
            return;
        };
        self.dismiss_download(id);
        self.show_settings_off();
        self.open_all(vec![path]);
    }

    /// Checks whether yt-dlp runs (`fetch: false`), or fetches it (`fetch: true`), off the UI thread.
    pub(crate) fn ytdlp_job(&mut self, fetch: bool) {
        if self.ytdlp_job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let waker = self.waker.clone();
        std::thread::Builder::new()
            .name("voidreel-ytdlp".into())
            .spawn(move || {
                let answer = if fetch {
                    download::fetch_tools()
                } else if download::have_tools() {
                    Ok(())
                } else {
                    Err(String::new())
                };
                let _ = tx.send(answer);
                if let Some(w) = waker {
                    w();
                }
            })
            .ok();
        self.ytdlp_job = Some(rx);
        if fetch {
            self.ytdlp_ready = None;
        }
    }

    fn receive_ytdlp(&mut self) -> bool {
        let Some(answer) = self.ytdlp_job.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return false;
        };
        self.ytdlp_job = None;
        self.ytdlp_ready = Some(answer.is_ok());
        match answer {
            Ok(()) => {}
            Err(why) if why.is_empty() => {}
            Err(why) => self.toast(why),
        }
        true
    }

    /// Shows the interface in `lang`, or follows Windows with `None`.
    pub(crate) fn set_lang(&mut self, lang: Option<i18n::Lang>) {
        self.lang = lang;
        let code = lang.map_or("", i18n::Lang::code);
        self.save("lang", &code.to_owned());
        if let Some(l) = lang {
            i18n::set(l);
        }
    }

    pub(crate) fn set_download_dir(&mut self, dir: PathBuf) {
        let text = dir.to_string_lossy().into_owned();
        self.download_dir = Some(dir);
        self.save("download_dir", &text);
    }

    /// Takes the answer of a link being resolved, if it has come.
    fn receive_link(&mut self) -> bool {
        let Some(rx) = &self.link_job else {
            return false;
        };
        let Ok(answer) = rx.try_recv() else {
            return false;
        };
        self.link_job = None;
        let (link, answer) = answer;
        match answer {
            Ok(found) => {
                self.links
                    .insert(found.link.clone(), (found.direct, found.title));
                self.play_link(found.link);
            }
            Err(why) if why == links::SEPARATE_STREAMS => self.play_by_saving(&link),
            Err(why) => self.toast(why),
        }
        true
    }

    /// Plays a link from a site that sends picture and sound apart: saves it to the cache with
    /// yt-dlp, joining picture and sound itself, and plays it once it's there.
    fn play_by_saving(&mut self, link: &str) {
        let Some(dir) = rune::dirs::AppDirs::new(APP_ID).map(|d| d.cache().join("streams")) else {
            return;
        };
        if self
            .downloads
            .iter()
            .all(|d| d.state != download::State::Running)
        {
            // Videos saved only to be played are cleared the next time.
            let _ = std::fs::remove_dir_all(&dir);
        }
        self.next_download += 1;
        let mut job = download::Download::start(self.next_download, link, &dir, self.waker.clone());
        job.play_when_done = true;
        self.downloads.push(job);
        self.toast(t("Getting the video ready…"));
    }

    fn remember(&mut self, path: &Path) {
        let key = path.to_string_lossy().into_owned();
        self.recent.retain(|p| *p != key);
        self.recent.insert(0, key);
        self.recent.truncate(RECENT_MAX);
        let recent = self.recent.clone();
        self.save("recent", &recent);
    }

    /// Stores where the open video is, so opening it again continues there. Positions near the
    /// start or the end are forgotten instead.
    fn save_position(&mut self) {
        let (Some(p), Some(path)) = (&self.player, &self.path) else {
            return;
        };
        let (time, duration) = (p.time(), p.duration().unwrap_or_default());
        if !(duration.is_finite() && duration > 60.0) || self.resume_at.is_some() {
            return;
        }
        let key = resume_key(path);
        let mut map = std::mem::take(&mut self.resume);
        if time > 10.0 && time < duration - 15.0 {
            map.insert(key, (time * 10.0).round() / 10.0);
        } else if map.remove(&key).is_none() {
            self.resume = map;
            return;
        }
        while map.len() > RESUME_MAX {
            let Some(first) = map.keys().next().cloned() else {
                break;
            };
            map.remove(&first);
        }
        self.save("resume", &map);
        self.resume = map;
    }

    fn clear(&mut self) {
        self.save_position();
        if let Some(old) = self.player.take() {
            old.pause();
        }
        self.new_title = Some("voidreel".into());
        self.name = None;
        self.path = None;
        self.last_frame = None;
        self.message = None;
        self.scrub = None;
        self.resume_at = None;
        self.subs.clear();
        self.sub_delay = 0.0;
        self.audio_tracks.clear();
        self.audio_track = 0;
        self.audio_delay = 0.0;
        self.tracks_job = None;
        self.loop_a = None;
        self.loop_b = None;
        self.view = picture::View::default();
        if let Some(preview) = self.preview.take() {
            preview.cancel();
        }
        self.hover = None;
        self.menu = None;
    }

    /// Leaves the video (its place is kept for Continue watching) for the start page.
    pub(crate) fn go_home(&mut self, tx: &mut Tx) {
        if self.mini.is_some() {
            self.toggle_mini(tx);
        }
        self.clear();
        self.queue.clear();
        self.index = 0;
        self.show_library = false;
        self.show_folders = false;
        self.settings_open = false;
        self.show_info = false;
    }

    fn error(&self) -> Option<&'static str> {
        self.message
            .or_else(|| match self.player.as_ref()?.state() {
                PlayerState::Failed(_) => Some(t("Try another file or an MP4 with H.264 video.")),
                _ => None,
            })
    }

    fn toggle(&mut self) {
        self.show_controls();
        if self.menu.take().is_some() {
            return;
        }
        if let Some(p) = &self.player {
            if p.is_playing() {
                p.pause();
            } else {
                p.play();
            }
        }
    }

    fn seek_to(&self, seconds: f64) {
        if let Some(p) = &self.player
            && let Some(t) = playback::target(seconds, p.duration().unwrap_or_default())
        {
            p.seek(t);
        }
    }

    fn skip(&self, seconds: f64) {
        if let Some(p) = &self.player {
            self.seek_to(p.time() + seconds);
        }
    }

    fn step_frame(&self, frames: i32) {
        if let Some(p) = &self.player {
            p.pause();
            p.step(frames);
        }
    }

    fn set_volume(&mut self, value: f32) {
        self.volume = value.clamp(0.0, 1.0);
        self.muted = self.volume == 0.0;
        if let Some(p) = &self.player {
            p.set_volume(self.volume);
            p.set_muted(self.muted);
        }
        let (volume, muted) = (self.volume, self.muted);
        self.save("volume", &volume);
        self.save("muted", &muted);
    }

    fn mute(&mut self) {
        if self.volume == 0.0 {
            self.set_volume(DEFAULT_VOLUME);
        } else {
            self.muted = !self.muted;
            if let Some(p) = &self.player {
                p.set_muted(self.muted);
            }
            let muted = self.muted;
            self.save("muted", &muted);
        }
    }

    fn set_rate(&mut self, rate: f32) {
        self.rate = rate.clamp(RATES[0], RATES[RATES.len() - 1]);
        if let Some(p) = &self.player {
            p.set_rate(self.rate);
        }
        self.toast(tf("Speed {rate}", &[("rate", &rate_label(self.rate))]));
    }

    fn nudge_rate(&mut self, step: isize) {
        let at = RATES
            .iter()
            .position(|r| *r >= self.rate - 0.001)
            .unwrap_or(RATES.len() - 1) as isize;
        let next = (at + step).clamp(0, RATES.len() as isize - 1) as usize;
        self.set_rate(RATES[next]);
    }

    fn set_fit(&mut self, fit: Fit) {
        self.fit = fit;
        self.toast(tf("Picture: {fit}", &[("fit", &t(fit.label()))]));
    }

    fn cycle_fit(&mut self) {
        self.set_fit(self.fit.next());
    }

    /// Next or previous file in the queue.
    fn skip_file(&mut self, step: isize) {
        if let Some(at) = queue::skip(self.queue.len(), self.index, step) {
            self.play_index(at);
        }
    }

    fn remove_from_queue(&mut self, at: usize) {
        if at >= self.queue.len() {
            return;
        }
        self.queue.remove(at);
        if at < self.index {
            self.index -= 1;
        } else if at == self.index {
            if self.queue.is_empty() {
                self.clear();
            } else {
                self.play_index(at.min(self.queue.len() - 1));
            }
        }
    }

    /// Moves a queue entry, keeping the playing one playing.
    fn move_in_queue(&mut self, from: usize, to: usize) {
        if from >= self.queue.len() || to >= self.queue.len() || from == to {
            return;
        }
        let entry = self.queue.remove(from);
        self.queue.insert(to, entry);
        self.index = if self.index == from {
            to
        } else if from < self.index && to >= self.index {
            self.index - 1
        } else if from > self.index && to <= self.index {
            self.index + 1
        } else {
            self.index
        };
    }

    /// A readable name for a queue entry.
    fn entry_title(&self, path: &Path) -> String {
        match links::link_of(path) {
            Some(link) => self
                .links
                .get(&link)
                .map(|(_, title)| title.clone())
                .unwrap_or_else(|| links::title_of(&link)),
            None => path
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }

    fn save_playlist(&mut self, to: &Path) {
        let mut to = to.to_path_buf();
        if !playlist::is_playlist(&to) {
            to.set_extension("m3u8");
        }
        let text = playlist::write(&self.queue, |p| self.entry_title(p));
        match std::fs::write(&to, text) {
            Ok(()) => self.toast(tf(
                "Saved the playlist “{name}”",
                &[("name", &file_name(&to))],
            )),
            Err(e) => self.toast(tf(
                "Couldn't save the playlist: {why}",
                &[("why", &e.to_string())],
            )),
        }
    }

    fn nudge_adjust(&mut self, knob: picture::Knob, steps: i32) {
        self.adjust.nudge(knob, steps);
    }

    fn reset_adjust(&mut self) {
        self.adjust = picture::Adjust::default();
    }

    fn turn(&mut self, by: i32) {
        self.view.turn(by);
        self.toast(match self.view.turns {
            0 => t("Picture upright"),
            1 => t("Picture turned right"),
            2 => t("Picture upside down"),
            _ => t("Picture turned left"),
        });
    }

    fn toggle_mirror(&mut self) {
        self.view.mirror = !self.view.mirror;
        self.toast(if self.view.mirror {
            t("Picture mirrored")
        } else {
            t("Picture not mirrored")
        });
    }

    fn zoom(&mut self, steps: i32) {
        self.view.zoom_by(steps);
        self.toast(tf("Zoom {z}", &[("z", &self.view.zoom_label())]));
    }

    fn reset_zoom(&mut self) {
        self.view.zoom = 1.0;
        self.view.pan = (0.0, 0.0);
        self.toast(tf("Zoom {z}", &[("z", &self.view.zoom_label())]));
    }

    /// Sets the sleep timer: `None` turns it off, `Some(None)` pauses at the end of this video,
    /// `Some(Some(m))` pauses in `m` minutes.
    fn set_sleep(&mut self, choice: Option<Option<u32>>) {
        self.restore_volume();
        self.sleep = choice.map(|c| match c {
            Some(minutes) => Sleep::At(self.now + f64::from(minutes) * 60.0, minutes),
            None => Sleep::EndOfVideo,
        });
        self.toast(match choice {
            None => t("Sleep timer off").to_owned(),
            Some(None) => t("Pausing at the end of this video").to_owned(),
            Some(Some(m)) => tf("Pausing in {n} min", &[("n", &m)]),
        });
    }

    /// Minutes left on the sleep timer, rounded up.
    pub(crate) fn sleep_left(&self) -> Option<u32> {
        match self.sleep? {
            Sleep::At(at, _) => Some(((at - self.now).max(0.0) / 60.0).ceil() as u32),
            Sleep::EndOfVideo => None,
        }
    }

    /// Which sleep timer choice is on, as `SLEEP_CHOICES` holds it.
    pub(crate) fn sleep_choice(&self) -> Option<Option<u32>> {
        Some(match self.sleep? {
            Sleep::At(_, minutes) => Some(minutes),
            Sleep::EndOfVideo => None,
        })
    }

    /// Puts the sound back to the chosen volume after a sleep fade.
    fn restore_volume(&self) {
        if let Some(p) = &self.player {
            p.set_volume(self.volume);
        }
    }

    /// Fades the sound and pauses when the sleep timer runs out. Returns whether to keep
    /// redrawing for the fade.
    fn tick_sleep(&mut self) -> bool {
        let Some(Sleep::At(at, _)) = self.sleep else {
            return false;
        };
        let left = at - self.now;
        if left <= 0.0 {
            if let Some(p) = &self.player {
                p.pause();
            }
            self.restore_volume();
            self.sleep = None;
            self.toast(t("Sleep timer: paused"));
            return true;
        }
        if left < SLEEP_FADE
            && let Some(p) = &self.player
        {
            p.set_volume(self.volume * (left / SLEEP_FADE) as f32);
            return true;
        }
        false
    }

    /// The open video's bookmarks.
    pub(crate) fn marks(&self) -> &[f64] {
        self.path
            .as_deref()
            .and_then(|p| self.bookmarks.get(&resume_key(p)))
            .map_or(&[], Vec::as_slice)
    }

    fn save_marks(&mut self, marks: Vec<f64>) {
        let Some(path) = &self.path else { return };
        let key = resume_key(path);
        let mut map = std::mem::take(&mut self.bookmarks);
        map.remove(&key);
        if !marks.is_empty() {
            map.insert(key, marks);
        }
        while map.len() > BOOKMARKS_MAX {
            let Some(first) = map.keys().next().cloned() else {
                break;
            };
            map.remove(&first);
        }
        self.save("bookmarks", &map);
        self.bookmarks = map;
    }

    fn add_bookmark(&mut self) {
        let Some(p) = &self.player else { return };
        let at = (p.time() * 10.0).round() / 10.0;
        let mut marks = self.marks().to_vec();
        if marks.iter().any(|m| (m - at).abs() < 1.0) {
            self.toast(t("There's a bookmark here already"));
            return;
        }
        marks.push(at);
        marks.sort_by(f64::total_cmp);
        self.save_marks(marks);
        self.toast(tf("Bookmarked {time}", &[("time", &playback::clock(at))]));
    }

    fn remove_bookmark(&mut self, at: usize) {
        let mut marks = self.marks().to_vec();
        if at < marks.len() {
            marks.remove(at);
            self.save_marks(marks);
        }
    }

    /// Jumps to the next bookmark after now (`forward`) or the one before.
    fn jump_bookmark(&mut self, forward: bool) {
        let Some(now) = self.player.as_ref().map(Player::time) else {
            return;
        };
        let marks = self.marks();
        let target = if forward {
            marks.iter().copied().find(|&m| m > now + 0.5)
        } else {
            marks.iter().rev().copied().find(|&m| m < now - 1.5)
        };
        match target {
            Some(m) => self.seek_to(m),
            None if marks.is_empty() => self.toast(t("No bookmarks yet. Press Ctrl+B to add one.")),
            None => {}
        }
    }

    /// Goes to a time typed as "1:23", "1:02:03", "90" (seconds) or "50%".
    fn go_to(&mut self, text: &str) {
        let duration = self
            .player
            .as_ref()
            .and_then(Player::duration)
            .filter(|d| d.is_finite())
            .unwrap_or(0.0);
        match playback::parse_time(text, duration) {
            Some(at) => {
                self.seek_to(at);
                self.menu = None;
                self.goto_input = TextEdit::default();
            }
            None => self.toast(t("Type a time like 1:23, 1:02:03 or 50%.")),
        }
    }

    /// Opens the menu with the time box, ready to type in.
    pub(crate) fn open_go_to(&mut self, tx: &mut Tx) {
        self.menu = Some(Menu::Marks);
        self.goto_input = TextEdit::default();
        self.show_controls();
        tx.focus_when_shown("goto-input", false);
    }

    /// Reads the sound outputs to offer in the Playback settings.
    pub(crate) fn refresh_outputs(&mut self) {
        self.outputs = if Player::supports_output_device() {
            rune::list_audio_output_devices()
                .into_iter()
                .map(|d| (d.id().to_owned(), d.name().to_owned()))
                .collect()
        } else {
            Vec::new()
        };
    }

    pub(crate) fn set_output(&mut self, id: Option<String>) {
        let saved = id.clone().unwrap_or_default();
        self.save("output_device", &saved);
        self.output_device = id;
        if let Some(p) = &self.player {
            p.set_output_device(self.live_output().as_deref());
        }
    }

    /// The chosen sound output while Windows still has it; otherwise `None`, the default
    /// output. A chosen device that is unplugged would leave videos silent, so they play on the
    /// default instead, and the choice comes back when the device does.
    fn live_output(&self) -> Option<String> {
        let id = self.output_device.as_deref()?;
        rune::list_audio_output_devices()
            .iter()
            .any(|d| d.id() == id)
            .then(|| id.to_owned())
    }

    fn cycle_repeat(&mut self) {
        self.repeat = self.repeat.next();
        let code = self.repeat.code();
        self.save("repeat", &code);
        self.toast(match self.repeat {
            Repeat::Off => t("Repeat off"),
            Repeat::All => t("Repeat all"),
            Repeat::One => t("Repeat this video"),
        });
    }

    fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        let shuffle = self.shuffle;
        self.save("shuffle", &shuffle);
        self.toast(if shuffle {
            t("Shuffle on")
        } else {
            t("Shuffle off")
        });
    }

    /// Plays whatever comes after the video that just ended.
    fn finished(&mut self) {
        if self.sleep == Some(Sleep::EndOfVideo) {
            self.sleep = None;
            self.toast(t("Sleep timer: paused"));
            return;
        }
        if !self.autoplay && self.repeat != Repeat::One {
            return;
        }
        let roll = (self.now * 1000.0) as u64 ^ 0x9e37_79b9;
        match queue::after(
            self.queue.len(),
            self.index,
            self.repeat,
            self.shuffle,
            roll,
        ) {
            Some(at) if at == self.index => {
                if let Some(p) = &self.player {
                    p.seek(0.0);
                    p.play();
                }
            }
            Some(at) => self.play_index(at),
            None => {}
        }
    }

    /// Loads a subtitle file next to the video with the same name.
    fn find_subtitles(&mut self, video: &Path) {
        if !self.auto_subs {
            return;
        }
        for ext in queue::SUBTITLE_EXTENSIONS {
            let candidate = video.with_extension(ext);
            if candidate.is_file() {
                self.add_subtitles(&candidate, false);
            }
        }
    }

    fn add_subtitles(&mut self, path: &Path, announce: bool) {
        let Some(p) = &self.player else {
            self.toast(t("Open a video before adding subtitles"));
            return;
        };
        let cues = std::fs::read(path)
            .map(|bytes| subs::parse(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default();
        let label = file_name(path);
        let Some(id) = (!cues.is_empty())
            .then(|| {
                p.add_text_track_webvtt(&subs::to_vtt(&cues, self.sub_delay), "und", Some(&label))
            })
            .flatten()
        else {
            self.toast(tf(
                "Couldn't read subtitles from {name}",
                &[("name", &label)],
            ));
            return;
        };
        p.select_text_track(Some(id));
        if announce {
            self.toast(tf("Subtitles: {name}", &[("name", &label)]));
        }
        self.subs.push(SubTrack { id, label, cues });
    }

    fn select_subtitles(&mut self, id: Option<u64>) {
        if let Some(p) = &self.player {
            p.select_text_track(id);
        }
        let label = id
            .and_then(|id| self.subs.iter().find(|t| t.id == id))
            .map_or_else(
                || t("Subtitles off").to_owned(),
                |track| tf("Subtitles: {name}", &[("name", &track.label)]),
            );
        self.toast(label);
    }

    fn cycle_subtitles(&mut self) {
        let Some(p) = &self.player else { return };
        if self.subs.is_empty() {
            self.toast(t(
                "No subtitles. Drop an .srt, .vtt or .ass file on the window",
            ));
            return;
        }
        let at = p
            .active_text_track()
            .and_then(|id| self.subs.iter().position(|t| t.id == id));
        let next = match at {
            None => Some(self.subs[0].id),
            Some(i) => self.subs.get(i + 1).map(|t| t.id),
        };
        self.select_subtitles(next);
    }

    fn shift_subtitles(&mut self, by: f64) {
        self.sub_delay = ((self.sub_delay + by) * 10.0).round() / 10.0;
        if let Some(p) = &self.player {
            for track in &self.subs {
                p.replace_text_track_webvtt(
                    track.id,
                    &subs::to_vtt(&track.cues, self.sub_delay),
                    "und",
                    Some(&track.label),
                );
            }
        }
        self.toast(tf(
            "Subtitle delay {s} s",
            &[("s", &format!("{:+.1}", self.sub_delay))],
        ));
    }

    fn set_sub_size(&mut self, size: f32) {
        self.sub_size = size;
        self.save("sub_size", &size);
    }

    /// B sets the loop start, then its end, then clears the loop.
    fn mark_loop(&mut self) {
        let Some(p) = &self.player else { return };
        let t = p.time();
        match (self.loop_a, self.loop_b) {
            (Some(a), None) if t > a + 0.2 => {
                self.loop_b = Some(t);
                self.toast(tf(
                    "Looping {from} – {to}",
                    &[("from", &playback::clock(a)), ("to", &playback::clock(t))],
                ));
            }
            (None, _) => {
                self.loop_a = Some(t);
                self.toast(tf(
                    "Loop from {from}. Press B again to set the end",
                    &[("from", &playback::clock(t))],
                ));
            }
            _ => {
                self.loop_a = None;
                self.loop_b = None;
                self.toast(crate::i18n::t("Loop off"));
            }
        }
    }

    /// Starts decoding the timeline's preview frames, once per video.
    fn want_preview(&mut self) {
        if self.preview.is_some() {
            return;
        }
        let (Some(p), Some(path)) = (&self.player, &self.path) else {
            return;
        };
        let Some(duration) = p.duration().filter(|d| d.is_finite() && *d > 0.0) else {
            return;
        };
        let step = duration / PREVIEW_FRAMES as f64;
        let mut request = Thumbnails::request(path.as_path())
            .times((0..PREVIEW_FRAMES).map(|i| (i as f64 + 0.5) * step))
            .max_size(240)
            .precision(ThumbnailPrecision::NearestKeyframe);
        if let Some(w) = &self.waker {
            request = request.waker(w.clone());
        }
        self.preview = Some(request.start());
    }

    /// Saves the frame on screen as a PNG in Pictures\voidreel.
    fn save_frame(&mut self) {
        let (Some(p), Some(path)) = (&self.player, &self.path) else {
            return;
        };
        let Some(dir) = rune::dirs::home().map(|h| h.join("Pictures").join("voidreel")) else {
            self.toast(t("Couldn't find your Pictures folder"));
            return;
        };
        let t = p.time();
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "frame".into());
        let out = dir.join(format!(
            "{stem} {}.png",
            playback::clock(t).replace(':', ".")
        ));
        let mut request = Thumbnails::request(path.as_path())
            .at(t)
            .max_size(8192)
            .precision(ThumbnailPrecision::Exact);
        if let Some(w) = &self.waker {
            request = request.waker(w.clone());
        }
        self.shot = Some((request.start(), out));
        self.toast(crate::i18n::t("Saving frame…"));
    }

    /// Hands a decoded frame to a background thread that encodes and writes it.
    fn finish_shot(&mut self) {
        let Some((strip, _)) = &self.shot else { return };
        let Some(frame) = strip.frame(0) else { return };
        if let Some(error) = frame.error() {
            let error = error.to_owned();
            self.shot = None;
            self.toast(tf("Couldn't save the frame: {why}", &[("why", &error)]));
            return;
        }
        if !frame.is_ready() {
            return;
        }
        let rgba = frame.pixels().to_rgba();
        let Some((_, out)) = self.shot.take() else {
            return;
        };
        let Some((w, h, rgba)) = rgba else {
            self.toast(t("Couldn't save the frame"));
            return;
        };
        let (tx, rx) = mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = rune::encode_png_rgba8(w, h, &rgba)
                .map_err(|e| e.to_string())
                .and_then(|png| {
                    if let Some(dir) = out.parent() {
                        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                    }
                    std::fs::write(&out, png).map_err(|e| e.to_string())?;
                    Ok(out)
                });
            let _ = tx.send(result);
            if let Some(w) = waker {
                w();
            }
        });
        self.saved = Some(rx);
    }

    fn set_theme(&mut self, id: &'static str) {
        self.theme_id = id.to_owned();
        self.save("theme", id);
    }

    fn set_mode(&mut self, mode: theme::Mode) {
        self.mode = mode;
        let code = mode.code();
        self.save("mode", &code);
    }

    fn set_skip(&mut self, seconds: f64) {
        self.skip_secs = seconds;
        self.save("skip_secs", &seconds);
    }

    /// Flips one of the on/off settings and saves it.
    fn flip_setting(&mut self, key: &'static str) {
        let slot = match key {
            "resume_enabled" => &mut self.resume_enabled,
            "autoplay" => &mut self.autoplay,
            "stay_awake" => &mut self.stay_awake,
            "auto_subs" => &mut self.auto_subs,
            "on_top" => &mut self.on_top,
            "check_updates" => &mut self.check_updates,
            _ => return,
        };
        *slot = !*slot;
        let value = *slot;
        self.save(key, &value);
        if key == "on_top" && self.mini.is_none() {
            window::set_on_top(value);
        }
        if key == "check_updates" {
            if value {
                self.check_for_update(true);
            } else {
                self.update_available = None;
            }
        }
    }

    /// Whether an update check is running.
    pub(crate) fn checking_update(&self) -> bool {
        self.update_job.is_some()
    }

    /// Check now in Settings › About: asks GitHub right away, even with daily checks off, and
    /// says what it found.
    pub(crate) fn check_update_now(&mut self) {
        if self.update_job.is_some() {
            return;
        }
        self.update_asked = true;
        self.start_update_check();
    }

    /// Asks GitHub for the latest voidreel off the UI thread, unless it was asked in the last
    /// day (or `now`).
    fn check_for_update(&mut self, now: bool) {
        if !self.check_updates || self.update_job.is_some() {
            return;
        }
        let last: u64 = self.prefs.get("update_checked").unwrap_or(0);
        if !now && update::now_secs().saturating_sub(last) < update::CHECK_EVERY {
            return;
        }
        self.start_update_check();
    }

    fn start_update_check(&mut self) {
        let (tx, rx) = mpsc::channel();
        let waker = self.waker.clone();
        std::thread::Builder::new()
            .name("voidreel-update".into())
            .spawn(move || {
                let _ = tx.send(update::latest());
                if let Some(w) = waker {
                    w();
                }
            })
            .ok();
        self.update_job = Some(rx);
    }

    fn receive_update(&mut self) -> bool {
        let Some(latest) = self.update_job.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return false;
        };
        self.update_job = None;
        let asked = std::mem::take(&mut self.update_asked);
        // Offline or GitHub unreachable: try again next launch.
        let Some(latest) = latest else {
            if asked {
                self.toast(t("Couldn't reach GitHub to check for updates."));
            }
            return true;
        };
        self.save("update_checked", &update::now_secs());
        self.save("update_latest", &latest);
        if !update::is_newer(&latest, update::CURRENT) {
            self.update_available = None;
            if asked {
                self.toast(tf(
                    "You have the latest version, voidreel {v}.",
                    &[("v", &update::CURRENT)],
                ));
            }
            return true;
        }
        let seen: Option<String> = self.prefs.get("update_told");
        if asked || seen.as_deref() != Some(latest.as_str()) {
            self.save("update_told", &latest);
            self.toast(tf(
                "voidreel {v} is out. Settings › About has the download.",
                &[("v", &latest)],
            ));
        }
        self.update_available = Some(latest);
        true
    }

    /// Keeps the window above others, or stops, and says so.
    pub(crate) fn toggle_on_top(&mut self) {
        self.flip_setting("on_top");
        self.toast(if self.on_top {
            t("Always on top")
        } else {
            t("No longer on top")
        });
    }

    /// Shrinks the window into a small player in the bottom-right corner that stays above
    /// other windows, or brings it back to its size.
    pub(crate) fn toggle_mini(&mut self, tx: &mut Tx) {
        match self.mini.take() {
            Some(size) => {
                tx.resize_window(size);
                tx.center_window();
                window::set_on_top(self.on_top);
            }
            None => {
                self.mini = Some(self.window_size.get());
                self.menu = None;
                self.show_queue = false;
                self.settings_open = false;
                self.show_library = false;
                // The work area clamps a far-away origin into its bottom-right corner.
                tx.set_window_frame([1.0e6, 1.0e6, MINI.0, MINI.1]);
                window::set_on_top(true);
            }
        }
    }

    fn open_settings(&mut self, tab: SettingsTab) {
        self.settings_open = true;
        self.settings_tab = tab;
        self.menu = None;
        self.show_folders = false;
        self.refresh_outputs();
    }

    /// Whether the library page covers the window: asked for, or the start screen once the
    /// library has folders.
    fn library_visible(&self) -> bool {
        self.show_library
            || (self.player.is_none() && self.message.is_none() && !self.library.folders.is_empty())
    }

    fn toggle_library(&mut self) {
        self.show_library = !self.library_visible();
        self.show_folders = false;
        if self.show_library
            && let Some(p) = &self.player
        {
            p.pause();
        }
    }

    fn save_folders(&mut self) {
        let folders: Vec<String> = self
            .library
            .folders
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        self.save("library_folders", &folders);
        self.library.rescan(self.waker.clone());
    }

    fn add_folder(&mut self, folder: PathBuf) {
        if !folder.is_dir() {
            self.toast(t("That folder isn't available"));
            return;
        }
        if !self.library.folders.contains(&folder) {
            self.library.folders.push(folder);
            self.library.place = None;
            self.save_folders();
        }
        self.show_library = true;
        self.toast(tf(
            "Watching {name}",
            &[(
                "name",
                &file_name(self.library.folders.last().unwrap_or(&PathBuf::new())),
            )],
        ));
    }

    fn remove_folder(&mut self, at: usize) {
        if at < self.library.folders.len() {
            self.library.folders.remove(at);
            self.library.place = None;
            self.save_folders();
        }
    }

    fn set_sort(&mut self, sort: library::Sort) {
        self.library.set_sort(sort);
        let code = sort.code();
        self.save("library_sort", &code);
    }

    pub(crate) fn set_library_view(&mut self, view: library::View) {
        self.library.view = view;
        self.library.refresh();
        let code = view.code();
        self.save("library_view", &code);
    }

    /// Plays every video under the open folder, in the order the grid shows them.
    pub(crate) fn play_folder(&mut self) {
        let all = self.library.play_all();
        if all.is_empty() {
            return;
        }
        self.queue = all
            .iter()
            .map(|&i| self.library.entries[i].path.clone())
            .collect();
        self.play_index(0);
    }

    /// Plays the `at`-th video in the grid, with the grid's videos, in its order, as the queue.
    fn play_from_library(&mut self, at: usize) {
        self.queue = self
            .library
            .shown
            .iter()
            .map(|&i| self.library.entries[i].path.clone())
            .collect();
        self.play_index(at);
    }

    /// Videos to pick up again: recently opened files with a saved position, newest first.
    pub(crate) fn continue_watching(&self) -> Vec<Resume<'_>> {
        self.recent
            .iter()
            .filter_map(|recent| {
                let prefix = format!("{recent}|");
                let (_, &at) = self.resume.iter().find(|(k, _)| k.starts_with(&prefix))?;
                let path = PathBuf::from(recent);
                let entry = self.library.entries.iter().find(|e| e.path == path);
                Some(Resume { path, at, entry })
            })
            .take(CONTINUE_MAX)
            .collect()
    }

    /// How far into an entry its resume point is, from 0 to 1.
    fn watched(&self, entry: &library::Entry) -> Option<f32> {
        let at = self.resume.get(&key_for(&entry.path, entry.size))?;
        let d = entry.duration?;
        Some((at / d).clamp(0.0, 1.0) as f32)
    }
}

/// The mini player's window size: a 16:9 picture below the title bar.
const MINI: (f32, f32) = (400.0, 225.0 + ui::TITLE_H);

/// How many videos the Continue watching row shows at most.
const CONTINUE_MAX: usize = 6;

/// A video to continue: where it stopped, and its library entry for the poster and length.
pub(crate) struct Resume<'a> {
    pub path: PathBuf,
    pub at: f64,
    pub entry: Option<&'a library::Entry>,
}

/// The key a file's resume point is stored under: its path and size, so a replaced file with the
/// same name starts over.
fn resume_key(path: &Path) -> String {
    key_for(path, std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

fn key_for(path: &Path, size: u64) -> String {
    format!("{}|{size}", path.to_string_lossy())
}

pub(crate) fn rate_label(rate: f32) -> String {
    let text = format!("{rate:.2}");
    format!("{}×", text.trim_end_matches('0').trim_end_matches('.'))
}

pub(crate) fn video_options() -> FileDialogOptions {
    let mut videos: Vec<&str> = queue::VIDEO_EXTENSIONS.to_vec();
    videos.extend(playlist::EXTENSIONS);
    let mut all = videos.clone();
    all.extend(queue::SUBTITLE_EXTENSIONS);
    let mut options = FileDialogOptions::new()
        .filter(t("Videos and playlists"), &videos)
        .filter(t("Videos, playlists and subtitles"), &all)
        .filter(t("All files"), &["*"]);
    options.title = t("Open video").into();
    options
}

fn choose(_: &mut State, tx: &mut Tx) {
    tx.open_files(video_options(), |s: &mut State, answer, _| match answer {
        Ok(Some(paths)) if !paths.is_empty() => s.open_all(paths),
        Ok(_) => (),
        Err(_) => {
            s.clear();
            s.message = Some(t(
                "The file picker couldn't open. Drop a video here instead.",
            ));
        }
    });
}

pub(crate) fn choose_playlist(_: &mut State, tx: &mut Tx) {
    let mut options = FileDialogOptions::new()
        .filter(t("Playlists"), playlist::EXTENSIONS)
        .filter(t("All files"), &["*"]);
    options.title = t("Open playlist").into();
    tx.open_files(options, |s: &mut State, answer, _| {
        if let Ok(Some(paths)) = answer
            && !paths.is_empty()
        {
            s.open_all(paths);
        }
    });
}

pub(crate) fn save_playlist_dialog(s: &mut State, tx: &mut Tx) {
    if s.queue.is_empty() {
        return;
    }
    let mut options = FileDialogOptions::new()
        .filter(t("Playlist"), &["m3u8"])
        .filter(t("Playlist for older players"), &["m3u"]);
    options.title = t("Save playlist").into();
    options.file_name = Some(format!("{}.m3u8", t("Playlist")));
    tx.save_file(options, |s: &mut State, answer, _| {
        if let Ok(Some(path)) = answer {
            s.save_playlist(&path);
        }
    });
}

fn choose_subtitles(_: &mut State, tx: &mut Tx) {
    let mut options = FileDialogOptions::new().filter(t("Subtitles"), queue::SUBTITLE_EXTENSIONS);
    options.title = t("Add subtitles").into();
    tx.open_file(options, |s: &mut State, answer, _| {
        if let Ok(Some(path)) = answer {
            s.add_subtitles(&path, true);
        }
    });
}

/// Shows the Open link dialog with its field focused.
pub(crate) fn open_link_dialog(s: &mut State, tx: &mut Tx) {
    if s.ytdlp_ready.is_none() {
        s.ytdlp_job(false);
    }
    s.link_open = true;
    s.menu = None;
    tx.focus("link-input", false);
}

pub(crate) fn choose_download_folder(_: &mut State, tx: &mut Tx) {
    let mut options = FileDialogOptions::new();
    options.title = t("Save downloads in").into();
    tx.open_folder(options, |s: &mut State, answer, _| {
        if let Ok(Some(path)) = answer {
            s.set_download_dir(path);
        }
    });
}

fn choose_folder(_: &mut State, tx: &mut Tx) {
    let mut options = FileDialogOptions::new();
    options.title = t("Add a folder to the library").into();
    tx.open_folder(options, |s: &mut State, answer, _| {
        if let Ok(Some(path)) = answer {
            s.add_folder(path);
        }
    });
}

fn on_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    s.show_controls();
    if event.is_command('o') {
        choose(s, tx);
        return true;
    }
    if s.link_open {
        if event.key == Key::Escape {
            s.link_open = false;
            return true;
        }
        return false;
    }
    if event.is_command('u') {
        open_link_dialog(s, tx);
        return true;
    }
    if event.is_command(',') {
        if s.settings_open {
            s.settings_open = false;
        } else {
            s.open_settings(s.settings_tab);
        }
        return true;
    }
    if s.settings_open {
        if event.key == Key::Escape {
            s.settings_open = false;
            return true;
        }
        return false;
    }
    if event.is_command('l') {
        s.toggle_library();
        return true;
    }
    if s.library_visible() {
        if event.key == Key::Escape {
            if std::mem::take(&mut s.show_folders) {
            } else if !s.search.text.is_empty() {
                s.search = TextEdit::default();
            } else if s.library.up() {
            } else if s.player.is_some() {
                s.show_library = false;
            }
            return true;
        }
        return false;
    }
    // Typing a time: keys belong to the box, not to the shortcuts.
    if tx.focused() == Some("goto-input") {
        if event.key == Key::Escape {
            s.menu = None;
            return true;
        }
        return false;
    }
    if event.key == Key::Escape {
        if s.menu.take().is_none() && !std::mem::take(&mut s.show_info) {
            if s.mini.is_some() {
                s.toggle_mini(tx);
            } else {
                tx.set_full_screen(false);
            }
        }
        return true;
    }
    if event.is_command('m') {
        s.toggle_mini(tx);
        return true;
    }
    if event.is_command('t') {
        s.toggle_on_top();
        return true;
    }
    if event.is_command('h') {
        s.go_home(tx);
        return true;
    }
    let shift = event.mods.shift;
    match &event.key {
        Key::Text(t) if t.eq_ignore_ascii_case("q") => {
            s.show_queue = !s.show_queue;
            return true;
        }
        Key::Media(MediaKey::Next) => {
            s.skip_file(1);
            return true;
        }
        Key::Media(MediaKey::Previous) => {
            s.skip_file(-1);
            return true;
        }
        _ => {}
    }
    if s.player.is_none() || s.error().is_some() {
        return false;
    }
    if event.is_command('s') {
        s.save_frame();
        return true;
    }
    if event.is_command('g') {
        s.open_go_to(tx);
        return true;
    }
    if event.is_command('b') {
        s.add_bookmark();
        return true;
    }
    if event.is_command('j') {
        s.nudge_audio_delay(-1);
        return true;
    }
    if event.is_command('k') {
        s.nudge_audio_delay(1);
        return true;
    }
    if event.is_command('r') {
        s.turn(if shift { -1 } else { 1 });
        return true;
    }
    if event.is_command('=') || event.is_command('+') {
        s.zoom(1);
        return true;
    }
    if event.is_command('-') {
        s.zoom(-1);
        return true;
    }
    if event.is_command('0') {
        s.reset_zoom();
        return true;
    }
    if event.mods.cmd && !event.mods.alt {
        match event.key {
            Key::Left => {
                s.jump_bookmark(false);
                return true;
            }
            Key::Right => {
                s.jump_bookmark(true);
                return true;
            }
            _ => {}
        }
    }
    if event.mods.cmd || event.mods.alt {
        return false;
    }
    match &event.key {
        Key::Text(t) => match t.to_lowercase().as_str() {
            " " | "k" => s.toggle(),
            "f" => tx.toggle_full_screen(),
            "m" => s.mute(),
            "j" => s.skip(-10.0),
            "l" => s.skip(10.0),
            "," | "<" => s.step_frame(-1),
            "." | ">" => s.step_frame(1),
            "[" | "{" => s.nudge_rate(-1),
            "]" | "}" => s.nudge_rate(1),
            "\\" | "|" => s.set_rate(1.0),
            "s" => s.cycle_subtitles(),
            "z" => s.shift_subtitles(-0.1),
            "x" => s.shift_subtitles(0.1),
            "a" => s.cycle_fit(),
            "b" => s.mark_loop(),
            "i" => s.show_info = !s.show_info,
            "n" => s.skip_file(1),
            "p" => s.skip_file(-1),
            "r" => s.cycle_repeat(),
            "h" => s.toggle_shuffle(),
            digit if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() => {
                let tenth = f64::from(digit.as_bytes()[0] - b'0') / 10.0;
                if let Some(d) = s.player.as_ref().and_then(Player::duration) {
                    s.seek_to(d * tenth);
                }
            }
            _ => return false,
        },
        Key::Media(MediaKey::PlayPause) => s.toggle(),
        Key::Media(MediaKey::Play) => {
            if let Some(p) = &s.player {
                p.play();
            }
        }
        Key::Media(MediaKey::Pause) => {
            if let Some(p) = &s.player {
                p.pause();
            }
        }
        Key::Left => s.skip(if shift { -30.0 } else { -s.skip_secs }),
        Key::Right => s.skip(if shift { 30.0 } else { s.skip_secs }),
        Key::Up => s.set_volume(s.volume + 0.05),
        Key::Down => s.set_volume(s.volume - 0.05),
        Key::Home => s.seek_to(0.0),
        Key::End => {
            if let Some(d) = s.player.as_ref().and_then(Player::duration) {
                s.seek_to(d);
            }
        }
        _ => return false,
    }
    true
}

fn init() -> State {
    let mut s = State::default();
    // `VOIDREEL_CLEAN=1` starts from default settings and an empty history without touching the
    // real ones, for README screenshots; `VOIDREEL_LIBRARY=<folder>` then fills the library.
    let clean = std::env::var_os("VOIDREEL_CLEAN").is_some();
    if clean {
        s.load_prefs(Prefs::memory());
        s.library.folders = std::env::var_os("VOIDREEL_LIBRARY")
            .map(|dir| vec![PathBuf::from(dir)])
            .unwrap_or_default();
        s.library.cache = Some(std::env::temp_dir().join("voidreel-clean-posters"));
    } else {
        s.load_prefs(Prefs::open(APP_ID));
        s.library.cache = rune::dirs::AppDirs::new(APP_ID).map(|d| d.cache().join("posters"));
    }
    if !clean && crash::take_last().is_some() {
        s.toast(t(
            "voidreel closed unexpectedly last time. Settings › About has the crash log.",
        ));
    }
    let args: Vec<PathBuf> = rune::extra_args().iter().map(PathBuf::from).collect();
    if !args.is_empty() {
        s.open_all(args);
    }
    s
}

fn setup(s: &mut State, waker: Waker) {
    if let Some(p) = &s.player {
        p.set_waker(waker.clone());
    }
    let images = ImageCache::new(waker.clone());
    s.logo = Some(images.load(LOGO));
    s.logo_active = Some(images.load(LOGO_ACTIVE));
    s.mark = Some(images.load(LOGO_MARK));
    s.images = Some(images);
    s.waker = Some(waker.clone());
    s.library.rescan(Some(waker));
    // Screenshot runs (`VOIDREEL_CLEAN`) stay offline.
    if std::env::var_os("VOIDREEL_CLEAN").is_none() {
        s.check_for_update(false);
        // Keep voidreel's own yt-dlp current; it looks at most once a week.
        std::thread::Builder::new()
            .name("voidreel-ytdlp-refresh".into())
            .spawn(|| {
                let _ = download::refresh_ytdlp(false);
            })
            .ok();
    }
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let hide_due = s.now < s.show_until && now >= s.show_until;
    let toast_due = s.toast.as_ref().is_some_and(|(_, until)| now >= *until);
    if toast_due {
        s.toast = None;
    }
    s.now = now;
    let link_changed = s.receive_link()
        | s.poll_downloads()
        | s.receive_ytdlp()
        | s.receive_update()
        | s.receive_tracks();
    if !s.top_applied {
        s.top_applied = !s.on_top || window::set_on_top(true);
        if !s.top_applied {
            // The window isn't shown yet: try again shortly.
            tx.wake_after(Duration::from_millis(200));
        }
    }
    if let Some(title) = s.new_title.take() {
        tx.set_title(title);
    }
    let mut changed = hide_due || toast_due || link_changed;
    if s.library.receive() {
        changed = true;
    }
    if s.search.text != s.library.query {
        let query = s.search.text.clone();
        s.library.set_query(&query);
        changed = true;
    }
    if s.shot.is_some() {
        s.finish_shot();
        changed = true;
    }
    if let Some(rx) = &s.saved
        && let Ok(result) = rx.try_recv()
    {
        s.saved = None;
        match result {
            Ok(path) => s.toast(tf("Saved {name}", &[("name", &file_name(&path))])),
            Err(e) => s.toast(tf("Couldn't save the frame: {why}", &[("why", &e)])),
        }
        changed = true;
    }
    if let Some((_, until)) = &s.toast {
        tx.wake_at(*until);
    }
    let playing = s.stay_awake && s.player.as_ref().is_some_and(Player::is_playing);
    if playing != s.keep_awake {
        s.keep_awake = playing;
        tx.set_keep_awake(playing);
    }
    if s.tick_sleep() {
        changed = true;
    }
    if let Some(Sleep::At(at, _)) = s.sleep {
        if at - now > SLEEP_FADE {
            tx.wake_at(at - SLEEP_FADE);
        } else {
            tx.wake_after(Duration::from_millis(100));
        }
    }
    let Some(p) = s.player.clone() else {
        return changed;
    };
    let state = p.state();
    // Continue where the video was left, once its length is known.
    if let Some(at) = s.resume_at
        && let Some(d) = p.duration().filter(|d| d.is_finite() && *d > 0.0)
    {
        s.resume_at = None;
        if at < d - 5.0 {
            p.seek(at);
            s.toast(tf(
                "Resumed at {time}. Press Home to start over",
                &[("time", &playback::clock(at))],
            ));
        }
    }
    if let (Some(a), Some(b)) = (s.loop_a, s.loop_b)
        && p.is_playing()
        && p.time() >= b
    {
        p.seek(a);
    }
    if playing && now - s.last_saved > 5.0 {
        s.last_saved = now;
        s.save_position();
    }
    // Rune presents the video independently. Update only the progress UI on a timer, and the
    // spinning logo while a file opens.
    if state == PlayerState::Loading {
        tx.wake_after(Duration::from_millis(16));
    } else if p.is_playing() || p.is_seeking() {
        tx.wake_after(Duration::from_millis(50));
    }
    let frame = (state.clone(), (p.time() * 20.0) as u64);
    if s.last_frame.as_ref() == Some(&frame) {
        return changed;
    }
    let ended = state == PlayerState::Ended
        && s.last_frame
            .as_ref()
            .is_some_and(|(old, _)| *old != PlayerState::Ended);
    s.last_frame = Some(frame);
    if ended {
        s.save_position();
        s.finished();
    }
    true
}

fn main() {
    crash::install();
    // The same file is the player, its setup and its uninstaller.
    match setup::mode() {
        setup::Mode::App => {}
        setup::Mode::Quiet => setup::run_quiet(),
        mode => {
            #[cfg(windows)]
            rune::set_app_icon_resource(1);
            ui::setup_view::run(mode);
            return;
        }
    }
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    // Installs from before 0.2.2 aren't on Windows' Default apps page yet.
    #[cfg(windows)]
    setup::list_for_default_apps();
    let spec = AppSpec {
        min_size: Some((380.0, 300.0)),
        fonts: &[
            include_bytes!("../assets/fonts/InterVariable.ttf"),
            include_bytes!("../assets/fonts/OpenMono-Regular.ttf"),
        ],
        families: (t("Inter"), t("OpenMono")),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        // Headless snapshot states: `voidreel --snap out.png --scene queue <video>`.
        scenes: &[
            ("controls", |s| s.show_until = f64::MAX),
            ("cinema", |s| {
                s.fit = Fit::Fill;
                s.show_until = f64::MAX;
            }),
            ("light-controls", |s| {
                s.mode = theme::Mode::Light;
                s.show_until = f64::MAX;
            }),
            ("queue", |s| {
                s.show_queue = true;
                s.show_until = f64::MAX;
            }),
            ("speed", |s| s.menu = Some(Menu::Speed)),
            ("subtitles", |s| s.menu = Some(Menu::Subtitles)),
            ("picture", |s| s.menu = Some(Menu::Picture)),
            ("adjust", |s| {
                s.menu = Some(Menu::Adjust);
                s.adjust.saturation = 0.0;
                s.adjust.contrast = 1.3;
                s.adjust.brightness = 1.1;
            }),
            ("turned", |s| {
                s.view.turns = 1;
                s.show_until = f64::MAX;
            }),
            ("zoomed", |s| {
                s.view.zoom = 2.0;
                s.view.pan = (0.3, 0.1);
                s.show_until = f64::MAX;
            }),
            ("marks", |s| {
                s.menu = Some(Menu::Marks);
                if let Some(path) = &s.path {
                    s.bookmarks.insert(resume_key(path), vec![6.0, 19.5, 41.0]);
                }
            }),
            ("sleep", |s| {
                s.menu = Some(Menu::Speed);
                s.sleep = Some(Sleep::At(s.now + 23.0 * 60.0, 30));
            }),
            ("queue-drag", |s| {
                s.show_queue = true;
                s.show_until = f64::MAX;
                s.queue_drag = Some((0, 2));
            }),
            ("info", |s| s.show_info = true),
            ("library", |s| s.show_library = true),
            ("library-folder", |s| {
                s.show_library = true;
                s.library.place = Some(library::Place {
                    root: 0,
                    path: vec!["Blender".into()],
                });
            }),
            ("link", |s| s.link_open = true),
            ("arabic", |s| {
                s.lang = Some(i18n::Lang::Ar);
                s.open_settings(SettingsTab::Appearance)
            }),
            ("arabic-home", |s| s.lang = Some(i18n::Lang::Ar)),
            ("chinese", |s| {
                s.lang = Some(i18n::Lang::Zh);
                s.open_settings(SettingsTab::Playback)
            }),
            ("japanese-link", |s| {
                s.lang = Some(i18n::Lang::Ja);
                s.link_open = true
            }),
            ("settings", |s| s.open_settings(SettingsTab::Appearance)),
            ("settings-about", |s| s.open_settings(SettingsTab::About)),
            ("settings-playback", |s| {
                s.open_settings(SettingsTab::Playback)
            }),
            ("light", |s| s.mode = theme::Mode::Light),
            ("light-library", |s| {
                s.mode = theme::Mode::Light;
                s.show_library = true;
            }),
            ("dracula", |s| s.theme_id = "dracula".into()),
            ("folders", |s| {
                s.show_library = true;
                s.show_folders = true;
            }),
        ],
        ..AppSpec::new("voidreel", (960.0, 620.0), init, ui::view)
    };
    App::new(spec)
        .color_scheme(ColorScheme::System)
        .titlebar(rune::Titlebar::new(ui::TITLE_H))
        // Inter has Latin, Greek and Cyrillic; other scripts use the fonts Windows ships.
        .script_fallback(*b"Arab", "Segoe UI")
        .script_fallback(*b"Hani", "Microsoft YaHei UI, Yu Gothic UI")
        .script_fallback(*b"Hira", "Yu Gothic UI, Meiryo UI")
        .script_fallback(*b"Kana", "Yu Gothic UI, Meiryo UI")
        .media_keys()
        .run();
}

#[cfg(test)]
mod tests;
