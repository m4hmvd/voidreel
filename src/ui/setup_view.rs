//! The setup and removal windows: one small window in the app's own look, with its logo, its
//! default theme and its languages.

use super::*;
use crate::setup::{self, Event, Mode};
use rune::{App, AppSpec, ColorScheme, FileDialogOptions, ImageCache, KeyEvent, Waker};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, channel};

const SIZE: (f32, f32) = (640.0, 470.0);
const BAR_H: f32 = 40.0;
const ICON: &[u8] = include_bytes!("../../assets/icon-1024.png");
const MARK: &[u8] = include_bytes!("../../assets/logo-mark.png");
const VERSION: &str = env!("CARGO_PKG_VERSION");

static MODE: OnceLock<Mode> = OnceLock::new();

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Phase {
    Ready,
    Working { step: &'static str, progress: f32 },
    Done(PathBuf),
    Failed(String),
}

pub(crate) struct SetupState {
    pub(crate) removing: bool,
    pub(crate) root: Option<PathBuf>,
    /// An earlier install was found, so this is an update.
    pub(crate) update: bool,
    pub(crate) desktop: bool,
    pub(crate) file_types: bool,
    pub(crate) purge: bool,
    pub(crate) phase: Phase,
    /// A language picked for a preview, instead of the system's.
    pub(crate) lang: Option<crate::i18n::Lang>,
    /// The theme voidreel was last set to here, or its default on a new PC.
    theme_id: String,
    mode: theme::Mode,
    job: Option<Receiver<Event>>,
    waker: Option<Waker>,
    images: Option<ImageCache>,
    icon: Option<Image>,
    mark: Option<Image>,
}

impl SetupState {
    pub(crate) fn new(mode: &Mode) -> Self {
        let (removing, root) = match mode {
            Mode::Uninstall(root) => (true, root.clone().or_else(setup::installed)),
            _ => (false, setup::default_root()),
        };
        SetupState {
            removing,
            update: !removing && setup::installed().is_some(),
            root,
            desktop: true,
            file_types: true,
            purge: false,
            phase: Phase::Ready,
            lang: None,
            theme_id: theme::DEFAULT_THEME.into(),
            mode: theme::Mode::Dark,
            job: None,
            waker: None,
            images: None,
            icon: None,
            mark: None,
        }
    }

    fn busy(&self) -> bool {
        matches!(self.phase, Phase::Working { .. })
    }

    /// Starts the install or the removal on a background thread.
    pub(crate) fn start(&mut self) {
        let Some(root) = self.root.clone() else {
            self.phase = Phase::Failed(t("Windows didn't say where programs go.").into());
            return;
        };
        let (tx, rx) = channel();
        let wake = self.waker.clone();
        let (removing, desktop, file_types, purge) =
            (self.removing, self.desktop, self.file_types, self.purge);
        self.phase = Phase::Working {
            step: if removing {
                "Removing voidreel…"
            } else {
                "Copying voidreel…"
            },
            progress: 0.0,
        };
        self.job = Some(rx);
        std::thread::spawn(move || {
            // Each report wakes the window.
            let (report, events) = channel::<Event>();
            let forward = std::thread::spawn(move || {
                for e in events {
                    let _ = tx.send(e);
                    if let Some(w) = &wake {
                        w();
                    }
                }
            });
            if removing {
                setup::uninstall(&root, purge, &report);
            } else {
                setup::install(&root, desktop, file_types, &report);
            }
            std::mem::drop(report);
            let _ = forward.join();
        });
    }

    fn receive(&mut self) -> bool {
        let Some(rx) = &self.job else { return false };
        let mut changed = false;
        while let Ok(event) = rx.try_recv() {
            changed = true;
            match event {
                Event::Step(step) => {
                    if let Phase::Working { step: s, .. } = &mut self.phase {
                        *s = step;
                    }
                }
                Event::Progress(p) => {
                    if let Phase::Working { progress, .. } = &mut self.phase {
                        *progress = p.max(*progress);
                    }
                }
                Event::Done(path) => {
                    // Removed: this temporary copy deletes itself once its window closes,
                    // however that happens.
                    if self.removing {
                        setup::delete_self_later();
                    }
                    self.phase = Phase::Done(path);
                }
                Event::Failed(why) => self.phase = Phase::Failed(why),
            }
        }
        if !self.busy() && changed {
            self.job = None;
        }
        changed
    }
}

fn init() -> SetupState {
    let mut s = SetupState::new(MODE.get().unwrap_or(&Mode::Install));
    // Wear the theme voidreel already has here, if it has run before.
    let prefs = rune::prefs::Prefs::open(crate::APP_ID);
    let clean = std::env::var_os("VOIDREEL_CLEAN").is_some();
    if clean && !s.removing {
        // Screenshots show a neutral folder, not this PC's user name.
        s.root = Some(PathBuf::from(
            r"C:\Users\you\AppData\Local\Programs\voidreel",
        ));
    }
    if !clean && let Some(id) = prefs.get::<String>("theme") {
        s.theme_id = id;
        s.mode = theme::Mode::from_code(prefs.get("mode").unwrap_or(0));
    }
    s
}

fn on_setup(s: &mut SetupState, waker: Waker) {
    let images = ImageCache::new(waker.clone());
    s.icon = Some(images.load(ICON));
    s.mark = Some(images.load(MARK));
    s.images = Some(images);
    s.waker = Some(waker);
}

fn poll(s: &mut SetupState, _now: f64, _tx: &mut Tx) -> bool {
    s.receive()
}

fn on_key(s: &mut SetupState, event: &KeyEvent, tx: &mut Tx) -> bool {
    if matches!(event.key, rune::Key::Escape) && !s.busy() {
        finish(s, tx);
        return true;
    }
    false
}

/// Closes the window; a finished removal also deletes this temporary uninstaller.
fn finish(_: &mut SetupState, tx: &mut Tx) {
    tx.quit();
}

fn choose_root(_: &mut SetupState, tx: &mut Tx) {
    let mut options = FileDialogOptions::new();
    options.title = t("Install voidreel in").into();
    tx.open_folder(options, |s: &mut SetupState, answer, _| {
        if let Ok(Some(path)) = answer {
            // A folder picked for the install gets voidreel's own folder inside it, unless it's
            // already one.
            let named = path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("voidreel"));
            s.root = Some(if named { path } else { path.join("voidreel") });
        }
    });
}

/// Runs the setup or removal window until it closes.
pub(crate) fn run(mode: Mode) {
    if let Mode::Uninstall(Some(root)) = &mode
        && setup::hop_out_of(root)
    {
        return;
    }
    if let Mode::Uninstall(None) = &mode
        && let Some(root) = setup::installed()
        && setup::hop_out_of(&root)
    {
        return;
    }
    let title = if matches!(mode, Mode::Uninstall(_)) {
        "Remove voidreel"
    } else {
        "voidreel setup"
    };
    let _ = MODE.set(mode);
    let spec = AppSpec {
        min_size: Some(SIZE),
        fonts: &[
            include_bytes!("../../assets/fonts/InterVariable.ttf"),
            include_bytes!("../../assets/fonts/OpenMono-Regular.ttf"),
        ],
        families: ("Inter", "OpenMono"),
        setup: Some(on_setup),
        poll: Some(poll),
        on_key: Some(on_key),
        // Snapshots: `VOIDREEL_SETUP=install voidreel --snap out.png --scene done`.
        scenes: &[
            ("working", |s| {
                s.phase = Phase::Working {
                    step: "Copying voidreel…",
                    progress: 0.62,
                }
            }),
            ("done", |s| {
                s.phase = Phase::Done(PathBuf::from("voidreel.exe"))
            }),
            ("failed", |s| {
                s.phase = Phase::Failed("voidreel is still open. Close it and try again.".into())
            }),
            ("update", |s| s.update = true),
            ("remove", |s| s.removing = true),
            ("removed", |s| {
                s.removing = true;
                s.phase = Phase::Done(PathBuf::new());
            }),
            ("arabic", |s| s.lang = Some(crate::i18n::Lang::Ar)),
        ],
        ..AppSpec::new(title, SIZE, init, view)
    };
    App::new(spec)
        .color_scheme(ColorScheme::System)
        .titlebar(rune::Titlebar::new(BAR_H))
        .script_fallback(*b"Arab", "Segoe UI")
        .script_fallback(*b"Hani", "Microsoft YaHei UI, Yu Gothic UI")
        .script_fallback(*b"Hira", "Yu Gothic UI, Meiryo UI")
        .script_fallback(*b"Kana", "Yu Gothic UI, Meiryo UI")
        .run();
}

/// A button with a word on it, the primary one solid.
fn word_button(key: &'static str, label: &'static str, primary: bool) -> El {
    let button = row()
        .key(key)
        .role("button")
        .label(label)
        .h(34.0)
        .min_w(96.0)
        .px(18.0)
        .center()
        .radius(8.0)
        .continuous_corners();
    let button = if primary {
        button
            .fill(rgb(PRIMARY))
            .hover_fill(rgb(PRIMARY_HOVER))
            .press_fill(rgb(PRIMARY_PRESS))
            .border_gradient(RIM, ink(0.25), black(0.08))
            .box_shadow(drop(1.0, 2.0, 0.36))
    } else {
        button
            .fill(ink(0.06))
            .hover_fill(ink(0.11))
            .border_gradient(RIM, ink(0.10), ink(0.05))
    };
    pressable(button).child(
        text(label)
            .font(STRONG)
            .color(if primary { rgb(PRIMARY_INK) } else { rgb(TEXT) })
            .a11y_hidden(),
    )
}

/// An option with a switch, like the ones in Settings.
fn option(
    key: &'static str,
    title: &'static str,
    about: &'static str,
    on: bool,
    flip: fn(&mut SetupState),
) -> El {
    let switch = pressable(
        el().key(format!("{key}-switch"))
            .role("switch")
            .label(title)
            .checked(on)
            .size(34.0, 20.0)
            .radius(6.0)
            .continuous_corners()
            .fill(if on { rgb(AMBER) } else { ink(0.14) })
            .border_gradient(RIM, ink(0.10), ink(0.06))
            .on_press(move |s: &mut SetupState| flip(s)),
    )
    .child(
        el().size(14.0, 14.0)
            .radius(4.0)
            .continuous_corners()
            .fill(Color::WHITE)
            .box_shadow(drop(1.0, 2.0, 0.3))
            .absolute(if on { 17.0 } else { 3.0 }, 3.0)
            .a11y_hidden(),
    );
    row()
        .key(key)
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(16.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut SetupState| flip(s))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title).font(STRONG).color(rgb(TEXT)).a11y_hidden())
                .child(text(about).font(DESCRIPTION).color(rgb(TEXT_FAINT)).wrap()),
        )
        .child(switch)
}

fn rule() -> El {
    el().h(1.0).w_full().fill(ink(0.07)).a11y_hidden()
}

fn panel(rows: Vec<El>) -> El {
    col()
        .w_full()
        .radius(12.0)
        .continuous_corners()
        .fill(ink(0.035))
        .border_gradient(RIM, ink(0.10), ink(0.05))
        .children(rows)
}

/// Where voidreel goes, with a way to pick another folder.
fn place(s: &SetupState) -> El {
    let path = s
        .root
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    row()
        .key("setup-place")
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .child(icon(&FOLDER, 16.0).color(rgb(TEXT_MUTED)).a11y_hidden())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(t("Install in")).font(STRONG).color(rgb(TEXT)))
                .child(
                    text(path.clone())
                        .font(FINE_MONO)
                        .color(rgb(TEXT_FAINT))
                        .truncate_fade()
                        .help_when_truncated(path),
                ),
        )
        .child(
            pressable(
                row()
                    .key("setup-change")
                    .role("button")
                    .label(t("Change…"))
                    .h(28.0)
                    .px(12.0)
                    .center()
                    .radius(7.0)
                    .continuous_corners()
                    .fill(ink(0.06))
                    .hover_fill(ink(0.11))
                    .on_press(choose_root),
            )
            .child(
                text(t("Change…"))
                    .font(STRONG)
                    .color(rgb(TEXT_SOFT))
                    .a11y_hidden(),
            ),
        )
}

/// The app's icon over a soft glow in the theme's accent, with a check once it's done.
fn hero_icon(s: &SetupState, done: bool) -> El {
    let size = 76.0;
    let mut slot = el().key("setup-icon").size(size, size).a11y_hidden();
    if let Some(image) = &s.icon {
        slot = slot.pixels_fit(image.pixels(), SurfaceFit::Fit);
    }
    let mut wrap = el()
        .size(size, size)
        .child(
            el().size(size * 1.9, size * 1.9)
                .absolute(-size * 0.45, -size * 0.45)
                .radius(size)
                .fill(rgb(AMBER).alpha(0.22))
                .blur(36.0)
                .a11y_hidden(),
        )
        .child(slot.absolute(0.0, 0.0));
    if done {
        wrap = wrap.child(
            el().key("setup-check")
                .size(28.0, 28.0)
                .absolute(size - 22.0, size - 22.0)
                .radius(14.0)
                .center()
                .fill(rgb(AMBER))
                .border_gradient(2.0, rgb(PAGE), rgb(PAGE))
                .child(icon(&CHECK, 14.0).color(Color::WHITE).a11y_hidden()),
        );
    }
    wrap
}

fn hero(s: &SetupState, title: String, about: String, done: bool) -> El {
    row()
        .w_full()
        .gap(22.0)
        .center_y()
        .child(hero_icon(s, done))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .child(
                    text(title)
                        .key("setup-title")
                        .font(HEADLINE)
                        .color(rgb(TEXT)),
                )
                .child(text(about).font(BODY).color(rgb(TEXT_MUTED)).wrap()),
        )
}

fn progress_bar(progress: f32, w: f32) -> El {
    let fill = (w * progress.clamp(0.0, 1.0)).max(8.0);
    el().key("setup-progress")
        .role("progressbar")
        .range_value(f64::from(progress), 0.0, 1.0)
        .w(w)
        .h(8.0)
        .radius(4.0)
        .fill(ink(0.08))
        .child(
            el().h(8.0)
                .animated_width(fill, Spring::new(0.35, 0.0))
                .radius(4.0)
                .fill(rgb(AMBER))
                .box_shadow(Shadow {
                    blur: 12.0,
                    color: rgb(AMBER).alpha(0.55),
                    ..Shadow::default()
                })
                .a11y_hidden(),
        )
}

fn titlebar(s: &SetupState, w: f32, trailing: f32) -> El {
    let mut mark = el().size(14.0, 14.0).a11y_hidden();
    if let Some(image) = &s.mark {
        mark = mark
            .pixels_fit(image.pixels(), SurfaceFit::Fit)
            .pixels_tint(rgb(TEXT_MUTED));
    }
    let what = if s.removing { t("Remove") } else { t("Setup") };
    row()
        .key("setup-titlebar")
        .w(w)
        .h(BAR_H)
        .pl(16.0)
        .pr(trailing + 8.0)
        .gap(8.0)
        .center_y()
        .window_drag()
        .child(mark)
        .child(text("voidreel").font(BODY).color(rgb(TEXT_FAINT)))
        .child(text("/").font(BODY).color(rgb(TEXT_FAINT)).a11y_hidden())
        .child(text(what).font(STRONG).color(rgb(TEXT)))
        .child(el().grow(1.0))
        .child(
            text(format!("v{VERSION}"))
                .font(FINE_MONO)
                .color(rgb(TEXT_FAINT)),
        )
}

/// The buttons along the foot, with a note on the left.
fn footer(note: Option<String>, buttons: Vec<El>) -> El {
    let mut foot = row().w_full().gap(10.0).center_y();
    foot = match note {
        Some(note) => foot.child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(8.0)
                .center_y()
                .child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(rgb(AMBER))
                        .a11y_hidden(),
                )
                .child(
                    text(note)
                        .font(DESCRIPTION)
                        .color(rgb(TEXT_FAINT))
                        .truncate(),
                ),
        ),
        None => foot.child(el().grow(1.0)),
    };
    foot.children(buttons)
}

fn body(s: &SetupState, w: f32) -> El {
    let inner = w - 2.0 * 40.0;
    let version = tf("Version {v}", &[("v", &VERSION)]);
    let mut page = col()
        .w_full()
        .grow(1.0)
        .px(40.0)
        .pt(28.0)
        .pb(28.0)
        .gap(24.0);
    match (&s.phase, s.removing) {
        (Phase::Ready, false) => {
            let (title, action) = if s.update {
                (t("Update voidreel"), t("Update"))
            } else {
                (t("Install voidreel"), t("Install"))
            };
            page = page
                .child(hero(
                    s,
                    title.into(),
                    format!("{} · {version}", t("A fast, simple video player.")),
                    false,
                ))
                .child(panel(vec![
                    option(
                        "setup-desktop",
                        t("Desktop shortcut"),
                        t("Put voidreel on your desktop as well as in the Start menu."),
                        s.desktop,
                        |s| s.desktop = !s.desktop,
                    ),
                    rule(),
                    option(
                        "setup-types",
                        t("Open videos with voidreel"),
                        t("Add voidreel to Open with for MP4, MKV, WebM and other videos."),
                        s.file_types,
                        |s| s.file_types = !s.file_types,
                    ),
                    rule(),
                    place(s),
                ]))
                .child(el().grow(1.0))
                .child(footer(
                    Some(t("Installs just for you. No admin rights needed.").into()),
                    vec![
                        word_button("setup-cancel", t("Cancel"), false)
                            .on_press(|s: &mut SetupState, tx: &mut Tx| finish(s, tx)),
                        word_button("setup-install", action, true)
                            .on_press(|s: &mut SetupState| s.start()),
                    ],
                ));
        }
        (Phase::Ready, true) => {
            page = page
                .child(hero(
                    s,
                    t("Remove voidreel?").into(),
                    t("This removes voidreel, its shortcuts and its place in Open with. Your videos stay where they are.").into(),
                    false,
                ))
                .child(panel(vec![option(
                    "setup-purge",
                    t("Also delete my settings"),
                    t("Your theme, library, watch history and the download tools."),
                    s.purge,
                    |s| s.purge = !s.purge,
                )]))
                .child(el().grow(1.0))
                .child(footer(
                    None,
                    vec![
                        word_button("setup-cancel", t("Keep it"), false)
                            .on_press(|s: &mut SetupState, tx: &mut Tx| finish(s, tx)),
                        word_button("setup-remove", t("Remove"), true)
                            .on_press(|s: &mut SetupState| s.start()),
                    ],
                ));
        }
        (Phase::Working { step, progress }, removing) => {
            let title = if removing {
                t("Removing voidreel…")
            } else if s.update {
                t("Updating voidreel…")
            } else {
                t("Installing voidreel…")
            };
            page = page
                .child(hero(
                    s,
                    title.into(),
                    t("This takes a few seconds.").into(),
                    false,
                ))
                .child(el().grow(1.0))
                .child(
                    col()
                        .w_full()
                        .gap(10.0)
                        .child(progress_bar(*progress, inner))
                        .child(
                            row()
                                .w_full()
                                .child(
                                    text(step_text(step))
                                        .font(BODY)
                                        .color(rgb(TEXT_MUTED))
                                        .grow(1.0),
                                )
                                .child(
                                    text(format!("{:.0}%", progress * 100.0))
                                        .font(MONO)
                                        .color(rgb(TEXT_FAINT)),
                                ),
                        ),
                )
                .child(el().grow(1.0));
        }
        (Phase::Done(exe), false) => {
            let exe = exe.clone();
            page = page
                .child(hero(
                    s,
                    t("voidreel is ready").into(),
                    t("Find it in the Start menu, or open it now.").into(),
                    true,
                ))
                .child(panel(vec![
                    row()
                        .key("setup-default")
                        .role("link")
                        .label(t("Make voidreel your default video player"))
                        .w_full()
                        .px(16.0)
                        .py(14.0)
                        .gap(12.0)
                        .center_y()
                        .cursor(Cursor::Pointer)
                        .hover_fill(ink(0.04))
                        .on_press(|_: &mut SetupState| setup::open_default_apps())
                        .child(icon(&PLAY, 14.0).color(rgb(AMBER)).a11y_hidden())
                        .child(
                            col()
                                .grow(1.0)
                                .gap(2.0)
                                .child(
                                    text(t("Make voidreel your default video player"))
                                        .font(STRONG)
                                        .color(rgb(TEXT))
                                        .a11y_hidden(),
                                )
                                .child(
                                    text(t("Opens Windows' Default apps, where you choose it."))
                                        .font(DESCRIPTION)
                                        .color(rgb(TEXT_FAINT)),
                                ),
                        )
                        .child(text("→").font(STRONG).color(rgb(TEXT_FAINT)).a11y_hidden()),
                ]))
                .child(el().grow(1.0))
                .child(footer(
                    None,
                    vec![
                        word_button("setup-close", t("Close"), false)
                            .on_press(|s: &mut SetupState, tx: &mut Tx| finish(s, tx)),
                        word_button("setup-open", t("Open voidreel"), true).on_press(
                            move |s: &mut SetupState, tx: &mut Tx| {
                                setup::launch(&exe);
                                finish(s, tx);
                            },
                        ),
                    ],
                ));
        }
        (Phase::Done(_), true) => {
            page = page
                .child(hero(
                    s,
                    t("voidreel was removed").into(),
                    t("Thanks for watching with it.").into(),
                    true,
                ))
                .child(el().grow(1.0))
                .child(footer(
                    None,
                    vec![
                        word_button("setup-close", t("Close"), true)
                            .on_press(|s: &mut SetupState, tx: &mut Tx| finish(s, tx)),
                    ],
                ));
        }
        (Phase::Failed(why), _) => {
            let title = if s.removing {
                t("voidreel couldn't be removed")
            } else {
                t("Setup couldn't finish")
            };
            page = page
                .child(hero(s, title.into(), reason_text(why), false))
                .child(el().grow(1.0))
                .child(footer(
                    None,
                    vec![
                        word_button("setup-close", t("Close"), false)
                            .on_press(|s: &mut SetupState, tx: &mut Tx| finish(s, tx)),
                        word_button("setup-retry", t("Try again"), true)
                            .on_press(|s: &mut SetupState| s.start()),
                    ],
                ));
        }
    }
    page
}

/// The steps and reasons come from the worker in English; they're translated here.
fn step_text(step: &str) -> &'static str {
    match step {
        "Closing voidreel…" => t("Closing voidreel…"),
        "Adding voidreel to the Start menu…" => t("Adding voidreel to the Start menu…"),
        "Removing voidreel…" => t("Removing voidreel…"),
        _ => t("Copying voidreel…"),
    }
}

fn reason_text(why: &str) -> String {
    match why {
        "voidreel is still open. Close it and try again." => {
            t("voidreel is still open. Close it and try again.").into()
        }
        "Windows didn't let voidreel be removed. Close voidreel and try again." => {
            t("Windows didn't let voidreel be removed. Close voidreel and try again.").into()
        }
        other => other.to_owned(),
    }
}

fn view(s: &SetupState, cx: &mut Cx<SetupState>) -> El {
    cx.keyboard_focus_only();
    let dark = s.mode.is_dark(cx.system_dark());
    theme::set(theme::find(&s.theme_id).palette(dark), dark);
    cx.caption_color(rgb(TEXT_MUTED));
    let (w, h) = cx.window_size();
    let lang = s
        .lang
        .or_else(|| cx.locale().and_then(crate::i18n::Lang::from_tag))
        .unwrap_or_default();
    crate::i18n::set(lang);
    let dir = if lang.rtl() {
        rune::Direction::Rtl
    } else {
        rune::Direction::Ltr
    };
    let trailing = cx.chrome_insets().trailing;
    col()
        .key("setup")
        .size(w, h)
        .fill(rgb(PAGE))
        // A faint wash of the accent from the top, as the start page's light falls.
        .child(
            el().size(w, h * 0.6)
                .absolute(0.0, 0.0)
                .linear_gradient(
                    std::f32::consts::PI,
                    [(0.0, rgb(AMBER).alpha(0.10)), (1.0, rgb(AMBER).alpha(0.0))],
                )
                .a11y_hidden(),
        )
        .child(titlebar(s, w, trailing))
        .child(body(s, w).dir(dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn window(s: SetupState) -> Runtime<SetupState> {
        let mut rt = Runtime::new(s, view, SIZE, Env::new(true, 1.0));
        rt.poll = Some(poll);
        rt.on_key = Some(on_key);
        rt.frame(0.0);
        rt
    }

    fn tap(rt: &mut Runtime<SetupState>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
    }

    #[test]
    fn the_install_screen_offers_its_options() {
        let mut rt = window(SetupState::new(&Mode::Install));
        assert!(rt.find("setup-install").is_some());
        assert!(rt.find("setup-cancel").is_some());
        assert!(rt.find("setup-change").is_some());
        assert!(rt.state.desktop && rt.state.file_types);
        tap(&mut rt, "setup-desktop-switch");
        assert!(!rt.state.desktop);
        // The whole row flips it too.
        tap(&mut rt, "setup-types");
        assert!(!rt.state.file_types);
    }

    #[test]
    fn the_removal_screen_asks_before_deleting_settings() {
        let mut rt = window(SetupState::new(&Mode::Uninstall(Some("C:\\v".into()))));
        assert!(rt.find("setup-remove").is_some());
        assert!(rt.find("setup-install").is_none());
        assert!(!rt.state.purge);
        tap(&mut rt, "setup-purge-switch");
        assert!(rt.state.purge);
    }

    #[test]
    fn progress_done_and_failure_screens() {
        let at = |phase: Phase| {
            let mut s = SetupState::new(&Mode::Install);
            s.phase = phase;
            window(s)
        };
        let rt = at(Phase::Working {
            step: "Copying voidreel…",
            progress: 0.5,
        });
        assert!(rt.find("setup-progress").is_some());
        let rt = at(Phase::Done("voidreel.exe".into()));
        assert!(rt.find("setup-open").is_some());
        assert!(rt.find("setup-check").is_some());
        let rt = at(Phase::Failed(
            "voidreel is still open. Close it and try again.".into(),
        ));
        assert!(rt.find("setup-retry").is_some());
    }

    #[test]
    fn reports_from_the_worker_move_the_screen_along() {
        let mut s = SetupState::new(&Mode::Install);
        let (tx, rx) = channel();
        s.job = Some(rx);
        s.phase = Phase::Working {
            step: "Copying voidreel…",
            progress: 0.0,
        };
        tx.send(Event::Progress(0.4)).unwrap();
        tx.send(Event::Step("Adding voidreel to the Start menu…"))
            .unwrap();
        assert!(s.receive());
        assert_eq!(
            s.phase,
            Phase::Working {
                step: "Adding voidreel to the Start menu…",
                progress: 0.4
            }
        );
        tx.send(Event::Done("x.exe".into())).unwrap();
        s.receive();
        assert_eq!(s.phase, Phase::Done("x.exe".into()));
        assert!(s.job.is_none());
    }
}
