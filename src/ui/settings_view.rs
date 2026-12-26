//! The settings page, laid out like OpenCode's: a column of sections with search on the left,
//! one section at a time on the right. Appearance (47 themes, light and dark), playback,
//! subtitles, the library's folders, the keyboard shortcuts, and credits.

use super::*;
use crate::{
    SKIP_CHOICES, SettingsTab,
    theme::{Mode, THEMES},
};
use rune::text_input;

const NAV_W: f32 = 232.0;
const NAV_GAP: f32 = 44.0;
const BODY_MAX: f32 = 720.0;
const TOP: f32 = 44.0;
const THEME_W: f32 = 158.0;
const THEME_GAP: f32 = 12.0;
const PAGE_TITLE: TextStyle = TextStyle::new(15.0, 600.0).lh(22.0).tracking(-0.1);

fn tab_icon(tab: SettingsTab) -> &'static Icon {
    match tab {
        SettingsTab::Appearance => &PALETTE,
        SettingsTab::Playback => &SLIDERS,
        SettingsTab::Subtitles => &SUBTITLES,
        SettingsTab::Library => &LIBRARY,
        SettingsTab::Shortcuts => &KEYBOARD,
        SettingsTab::About => &INFO,
    }
}

/// What each section is about, for its subtitle and for search.
fn tab_about(tab: SettingsTab) -> &'static str {
    match tab {
        SettingsTab::Appearance => t("Choose the color theme and whether it is light or dark"),
        SettingsTab::Playback => t("Resume, autoplay, skip length and sound output"),
        SettingsTab::Subtitles => t("Load subtitles automatically, size and timing"),
        SettingsTab::Library => t("The folders voidreel watches for videos"),
        SettingsTab::Shortcuts => t("Every keyboard shortcut"),
        SettingsTab::About => t("Version and credits"),
    }
}

/// Words that find a section in search, besides its name and subtitle.
fn tab_words(tab: SettingsTab) -> &'static str {
    match tab {
        SettingsTab::Appearance => {
            "theme color colour mode dark light system palette dracula nord catppuccin"
        }
        SettingsTab::Playback => {
            "resume continue autoplay next queue screen sleep awake skip seconds speed top pin mini sound audio output speakers headphones device"
        }
        SettingsTab::Subtitles => "captions srt vtt ass size delay timing text",
        SettingsTab::Library => "folders watch scan rescan videos add remove",
        SettingsTab::Shortcuts => "keys keyboard hotkeys",
        SettingsTab::About => "version license credits opencode rune fonts",
    }
}

/// The sections that match the search, in order.
fn matches(s: &State) -> Vec<SettingsTab> {
    let query = s.settings_search.text.trim().to_lowercase();
    SettingsTab::ALL
        .into_iter()
        .filter(|&tab| {
            query.is_empty()
                || query.split_whitespace().all(|word| {
                    tab.label().to_lowercase().contains(word)
                        || tab_about(tab).to_lowercase().contains(word)
                        || tab_words(tab).contains(word)
                })
        })
        .collect()
}

fn nav_item(s: &State, tab: SettingsTab) -> El {
    let on = s.settings_tab == tab;
    pressable(
        row()
            .key(format!("settings-tab-{}", tab.label().to_lowercase()))
            .role("tab")
            .label(tab.label())
            .checked(on)
            .w_full()
            .h(30.0)
            .px(8.0)
            .gap(10.0)
            .center_y()
            .radius(6.0)
            .continuous_corners()
            .fill(if on { ink(0.09) } else { Color::TRANSPARENT })
            .hover_fill(if on { ink(0.09) } else { ink(0.05) })
            .hover_group()
            .on_press(move |s: &mut State| {
                s.settings_tab = tab;
                if tab == SettingsTab::Playback {
                    s.refresh_outputs();
                }
            }),
    )
    .child(
        icon(tab_icon(tab), 14.0)
            .color(if on { rgb(TEXT) } else { rgb(TEXT_MUTED) })
            .group_color(rgb(TEXT))
            .a11y_hidden(),
    )
    .child(
        text(tab.label())
            .font(BODY)
            .color(if on { rgb(TEXT) } else { rgb(TEXT_SOFT) })
            .a11y_hidden(),
    )
}

fn nav(s: &State) -> El {
    let found = matches(s);
    let mut list = col()
        .key("settings-nav-list")
        .role("tablist")
        .label(t("Settings sections"))
        .w_full()
        .gap(2.0);
    // Three groups, as in OpenCode: how it looks and plays, where videos come from, about.
    let groups: [&[SettingsTab]; 3] = [
        &[
            SettingsTab::Appearance,
            SettingsTab::Playback,
            SettingsTab::Subtitles,
        ],
        &[SettingsTab::Library, SettingsTab::Shortcuts],
        &[SettingsTab::About],
    ];
    let mut first = true;
    for group in groups {
        let shown: Vec<SettingsTab> = group
            .iter()
            .copied()
            .filter(|t| found.contains(t))
            .collect();
        if shown.is_empty() {
            continue;
        }
        if !first {
            list = list.child(el().h(14.0).a11y_hidden());
        }
        first = false;
        for tab in shown {
            list = list.child(nav_item(s, tab));
        }
    }
    if found.is_empty() {
        list = list.child(
            text(t("No settings match"))
                .key("settings-no-match")
                .font(DESCRIPTION)
                .color(rgb(TEXT_FAINT))
                .px(8.0)
                .py(6.0),
        );
    }
    col()
        .key("settings-nav")
        .w(NAV_W)
        .pt(TOP)
        .child(
            pressable(
                row()
                    .key("settings-back")
                    .role("button")
                    .label(t("Back to app"))
                    .h(28.0)
                    .px(8.0)
                    .gap(10.0)
                    .center_y()
                    .radius(6.0)
                    .hover_fill(ink(0.05))
                    .hover_group()
                    .help_keys([t("Esc")])
                    .on_press(|s: &mut State| s.settings_open = false),
            )
            .child(
                icon(&ARROW_LEFT, 14.0)
                    .mirror_in_rtl()
                    .color(rgb(TEXT_MUTED))
                    .group_color(rgb(TEXT))
                    .a11y_hidden(),
            )
            .child(
                text(t("Back to app"))
                    .font(BODY)
                    .color(rgb(TEXT_SOFT))
                    .a11y_hidden(),
            ),
        )
        .child(
            row()
                .key("settings-search-box")
                .w_full()
                .h(30.0)
                .mt(36.0)
                .mb(12.0)
                .pl(8.0)
                .gap(10.0)
                .center_y()
                .radius(6.0)
                .continuous_corners()
                .hover_fill(ink(0.04))
                .child(icon(&SEARCH, 14.0).color(rgb(TEXT_FAINT)).a11y_hidden())
                .child(
                    text_input(&s.settings_search, BODY)
                        .key("settings-search")
                        .label(t("Search settings"))
                        .placeholder(t("Search"), rgb(TEXT_FAINT))
                        .color(rgb(TEXT))
                        .grow(1.0)
                        .min_w(0.0)
                        .on_edit(|s: &mut State| &mut s.settings_search),
                ),
        )
        .child(list)
}

/// A section heading inside a page, with an optional line under it.
fn heading(title: &'static str, note: Option<String>) -> El {
    let mut h = col()
        .w_full()
        .gap(3.0)
        .mb(12.0)
        .child(text(title).font(STRONG).color(rgb(TEXT)));
    if let Some(note) = note {
        h = h.child(text(note).font(DESCRIPTION).color(rgb(TEXT_FAINT)));
    }
    h
}

/// One setting: its name and a line of explanation on the left, its control on the right.
fn setting(key: &'static str, title: &'static str, about: impl Into<String>, control: El) -> El {
    row()
        .key(key)
        .w_full()
        .py(15.0)
        .gap(24.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(text(title).font(STRONG).color(rgb(TEXT)))
                .child(
                    text(about.into())
                        .font(DESCRIPTION)
                        .color(rgb(TEXT_BODY))
                        .wrap(),
                ),
        )
        .child(control)
}

fn rule() -> El {
    el().w_full().h(1.0).fill(ink(0.07)).a11y_hidden()
}

/// A rounded group of settings separated by hairlines, like OpenCode's preference cards.
fn group(rows: Vec<El>) -> El {
    let count = rows.len();
    let mut g = col()
        .w_full()
        .px(20.0)
        .radius(10.0)
        .continuous_corners()
        .fill(ink(0.03))
        .border_gradient(RIM, ink(0.08), ink(0.06))
        .mb(28.0);
    for (at, r) in rows.into_iter().enumerate() {
        g = g.child(r);
        if at + 1 < count {
            g = g.child(rule());
        }
    }
    g
}

/// An on/off switch: a small rounded rectangle, the accent when on.
fn switch(key: &'static str, label: &'static str, on: bool) -> El {
    pressable(
        el().key(key)
            .role("switch")
            .label(label)
            .checked(on)
            .size(30.0, 18.0)
            .radius(5.0)
            .continuous_corners()
            .fill(if on { rgb(AMBER) } else { ink(0.14) })
            .border_gradient(RIM, ink(0.10), ink(0.06))
            .on_press(move |s: &mut State| s.flip_setting(key)),
    )
    .child(
        el().key(format!("{key}-knob"))
            .size(12.0, 12.0)
            .radius(3.5)
            .continuous_corners()
            .fill(Color::WHITE)
            .box_shadow(drop(1.0, 2.0, 0.3))
            .absolute(if on { 15.0 } else { 3.0 }, 3.0)
            .a11y_hidden(),
    )
}

/// A row of mutually exclusive choices.
fn segmented<T: Copy + PartialEq + 'static>(
    key: &'static str,
    options: Vec<(String, String, T)>,
    current: T,
    pick: fn(&mut State, T),
) -> El {
    row()
        .key(key)
        .role("radiogroup")
        .h(32.0)
        .px(2.0)
        .gap(2.0)
        .center_y()
        .radius(8.0)
        .continuous_corners()
        .fill(ink(0.05))
        .children(options.into_iter().map(move |(id, label, value)| {
            let on = value == current;
            pressable(
                row()
                    .key(format!("{key}-{id}"))
                    .role("radio")
                    .label(label.clone())
                    .checked(on)
                    .h(28.0)
                    .min_w(44.0)
                    .px(12.0)
                    .center()
                    .radius(6.0)
                    .continuous_corners()
                    .fill(if on { rgb(GLASS) } else { Color::TRANSPARENT })
                    .box_shadow(if on {
                        drop(1.0, 2.0, 0.3)
                    } else {
                        Shadow::default()
                    })
                    .hover_fill(if on { rgb(GLASS) } else { ink(0.05) })
                    .on_press(move |s: &mut State| pick(s, value)),
            )
            .child(
                text(label)
                    .font(LABEL)
                    .color(if on { rgb(TEXT) } else { rgb(TEXT_MUTED) })
                    .a11y_hidden(),
            )
        }))
}

/// A theme as a card: a small picture of its page, a raised panel with lines of text, the
/// accent and three syntax colors, its name below, and a check badge when it is the one in use.
fn theme_card(s: &State, at: usize, dark: bool) -> El {
    let t = &THEMES[at];
    let p = t.palette(dark);
    let on = s.theme_id == t.id;
    let c = Color::srgb;
    let (pw, ph) = (THEME_W - 16.0, 68.0);
    let inner = pw - 20.0;
    let preview =
        el().key("theme-preview")
            .size(pw, ph)
            .radius(6.0)
            .continuous_corners()
            .clip_rounded(6.0)
            .fill(c(p.bg))
            .border_gradient(RIM, ink(0.10), ink(0.10))
            .a11y_hidden()
            .child(
                el().absolute(10.0, 10.0)
                    .size(inner, ph - 10.0)
                    .radius(4.0)
                    .fill(c(p.panel))
                    .border_gradient(RIM, c(p.line), c(p.line))
                    .child(
                        el().absolute(8.0, 9.0)
                            .size(22.0, 5.0)
                            .radius(2.5)
                            .fill(c(p.accent)),
                    )
                    .child(
                        el().absolute(8.0, 21.0)
                            .size(inner * 0.62, 3.5)
                            .radius(1.75)
                            .fill(c(p.text)),
                    )
                    .child(
                        el().absolute(8.0, 30.0)
                            .size(inner * 0.44, 3.5)
                            .radius(1.75)
                            .fill(c(p.body)),
                    )
                    .children([p.keyword, p.string, p.kind].into_iter().enumerate().map(
                        |(i, k)| {
                            el().absolute(8.0 + i as f32 * 11.0, 42.0)
                                .size(7.0, 7.0)
                                .radius(3.5)
                                .fill(c(k))
                        },
                    )),
            );
    let id = t.id;
    let mut card = pressable(
        col()
            .key(format!("theme-{id}"))
            .role("radio")
            .label(t.name)
            .checked(on)
            .w(THEME_W)
            .pt(8.0)
            .px(8.0)
            .gap(0.0)
            .items_center()
            .radius(10.0)
            .continuous_corners()
            .fill(if on { ink(0.06) } else { ink(0.025) })
            .hover_fill(ink(0.06))
            .border_gradient(
                if on { 1.5 } else { RIM },
                if on { rgb(AMBER) } else { ink(0.09) },
                if on { rgb(AMBER) } else { ink(0.06) },
            )
            .on_press(move |s: &mut State| s.set_theme(id)),
    )
    .child(preview)
    .child(
        text(t.name)
            .font(DESCRIPTION)
            .color(if on { rgb(TEXT) } else { rgb(TEXT_SOFT) })
            .truncate()
            .max_w(THEME_W - 16.0)
            .py(9.0)
            .a11y_hidden(),
    );
    if on {
        card = card.child(
            el().key("theme-check")
                .absolute(THEME_W - 22.0, 4.0)
                .size(18.0, 18.0)
                .radius(9.0)
                .center()
                .fill(rgb(AMBER))
                .box_shadow(drop(1.0, 3.0, 0.35))
                .a11y_hidden()
                .child(icon(&CHECK, 11.0).color(Color::WHITE)),
        );
    }
    card
}

/// The interface language: follow Windows, or one of the languages voidreel speaks.
fn languages(s: &State, pane_w: f32) -> El {
    use crate::i18n::Lang;
    let choices: Vec<(String, &'static str, Option<Lang>)> =
        std::iter::once(("lang-system".to_owned(), t("Same as Windows"), None))
            .chain(
                Lang::ALL
                    .into_iter()
                    .map(|l| (format!("lang-{}", l.code()), l.name(), Some(l))),
            )
            .collect();
    let cols = ((pane_w / 150.0).floor() as usize).clamp(2, 4);
    let cell = (pane_w - 8.0 * (cols - 1) as f32) / cols as f32;
    let mut grid = col().key("languages").w_full().gap(8.0).mb(24.0);
    for chunk in choices.chunks(cols) {
        let mut line = row().w_full().gap(8.0);
        for (key, name, lang) in chunk {
            let lang = *lang;
            let on = s.lang == lang;
            line = line.child(
                pressable(
                    row()
                        .key(key.clone())
                        .role("radio")
                        .label(*name)
                        .checked(on)
                        .w(cell)
                        .h(36.0)
                        .px(12.0)
                        .center_y()
                        .radius(8.0)
                        .continuous_corners()
                        .fill(if on { ink(0.10) } else { ink(0.03) })
                        .hover_fill(ink(0.12))
                        .border_gradient(RIM, ink(if on { 0.22 } else { 0.08 }), ink(0.05))
                        .on_press(move |s: &mut State| s.set_lang(lang)),
                )
                .child(
                    text(*name)
                        .font(BODY)
                        .color(rgb(if on { TEXT } else { TEXT_SOFT }))
                        .truncate()
                        .a11y_hidden(),
                ),
            );
        }
        grid = grid.child(line);
    }
    grid
}

fn appearance(s: &State, pane_w: f32, dark: bool) -> El {
    let modes = Mode::ALL
        .into_iter()
        .map(|m| (m.label().to_lowercase(), t(m.label()).to_owned(), m))
        .collect();
    let cols = (((pane_w + THEME_GAP) / (THEME_W + THEME_GAP)).floor() as usize).max(1);
    let current = crate::theme::find(&s.theme_id);
    let mut grid = col().key("themes").w_full().gap(18.0);
    for start in (0..THEMES.len()).step_by(cols) {
        grid =
            grid.child(row().gap(THEME_GAP).children(
                (start..(start + cols).min(THEMES.len())).map(|i| theme_card(s, i, dark)),
            ));
    }
    col()
        .w_full()
        .child(heading(t("Language"), None))
        .child(languages(s, pane_w))
        .child(heading(t("Color scheme"), None))
        .child(group(vec![setting(
            "setting-mode",
            t("Mode"),
            t("Follow Windows, or always use the light or dark version of the theme."),
            segmented("mode", modes, s.mode, State::set_mode),
        )]))
        .child(heading(
            t("Theme"),
            Some(tf(
                "{name} · {n} themes from OpenCode, each with a light and dark version",
                &[("name", &current.name), ("n", &THEMES.len())],
            )),
        ))
        .child(grid)
}

fn playback(s: &State) -> El {
    let skips = SKIP_CHOICES
        .iter()
        .map(|&v| (format!("{v}"), format!("{v} s"), v))
        .collect();
    col()
        .w_full()
        .child(heading(t("General"), None))
        .child(group(vec![
            setting(
                "setting-resume",
                t("Resume where you left off"),
                t("Reopening a video longer than a minute continues from the last position."),
                switch(
                    "resume_enabled",
                    t("Resume where you left off"),
                    s.resume_enabled,
                ),
            ),
            setting(
                "setting-autoplay",
                t("Play the next video"),
                t("When a video ends, the queue moves on to the next one."),
                switch("autoplay", t("Play the next video"), s.autoplay),
            ),
            setting(
                "setting-awake",
                t("Keep the screen on"),
                t("Stop Windows from sleeping or dimming while a video plays."),
                switch("stay_awake", t("Keep the screen on"), s.stay_awake),
            ),
            setting(
                "setting-on-top",
                t("Keep the window on top"),
                t("Stay above other windows. Ctrl+T switches it; the mini player (Ctrl+M) is always on top."),
                switch("on_top", t("Keep the window on top"), s.on_top),
            ),
            setting(
                "setting-skip",
                t("Skip length"),
                t("How far the arrow keys and skip buttons jump. Shift+arrow always skips 30 s."),
                segmented("skip", skips, s.skip_secs, State::set_skip),
            ),
        ]))
        .children(sound_output(s))
        .child(default_player())
}

/// Making voidreel the player Windows opens videos with. Windows only lets people choose that
/// themselves, on its Default apps page.
fn default_player() -> El {
    col()
        .w_full()
        .child(heading(t("Default player"), None))
        .child(group(vec![setting(
            "setting-default-player",
            t("Make voidreel your default video player"),
            t("Opens Windows' Default apps page at voidreel. Choose Set default there to open every video type with it."),
            small_button(
                "open-default-apps",
                t("Open Windows settings"),
                t("Open Windows settings"),
            )
            .on_press(|_: &mut State, _: &mut Tx| crate::setup::open_default_apps()),
        )]))
}

/// The speakers or headphones videos play through, where Windows lets an app choose.
fn sound_output(s: &State) -> Option<El> {
    if s.outputs.is_empty() {
        return None;
    }
    let choices = std::iter::once((None, t("Same as Windows").to_owned())).chain(
        s.outputs
            .iter()
            .map(|(id, name)| (Some(id.clone()), name.clone())),
    );
    let rows = choices
        .enumerate()
        .map(|(at, (id, name))| {
            let on = s.output_device == id;
            pressable(
                row()
                    .key(format!("output-{at}"))
                    .role("radio")
                    .label(name.clone())
                    .checked(on)
                    .w_full()
                    .h(40.0)
                    .gap(10.0)
                    .center_y()
                    .on_press(move |s: &mut State| s.set_output(id.clone())),
            )
            .child(
                el().size(16.0, 16.0)
                    .center()
                    .a11y_hidden()
                    .children(on.then(|| icon(&CHECK, 14.0).color(rgb(AMBER)))),
            )
            .child(
                text(name)
                    .font(BODY)
                    .color(rgb(if on { TEXT } else { TEXT_SOFT }))
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0)
                    .a11y_hidden(),
            )
        })
        .collect();
    Some(
        col()
            .key("sound-output")
            .w_full()
            .role("radiogroup")
            .label(t("Sound output"))
            .child(heading(t("Sound output"), None))
            .child(group(rows)),
    )
}

fn subtitles(s: &State) -> El {
    let sizes = SUB_SIZES
        .iter()
        .map(|&(v, l)| (l.to_lowercase(), l.to_owned(), v))
        .collect();
    col()
        .w_full()
        .child(heading(t("General"), None))
        .child(group(vec![
            setting(
                "setting-auto-subs",
                t("Load matching subtitles"),
                t("Open an .srt, .vtt or .ass file with the same name as the video automatically."),
                switch("auto_subs", t("Load matching subtitles"), s.auto_subs),
            ),
            setting(
                "setting-sub-size",
                t("Text size"),
                t("Subtitles scale with the window, starting from this size."),
                segmented("sub-size", sizes, s.sub_size, State::set_sub_size),
            ),
            setting(
                "setting-sub-delay",
                t("Timing"),
                t("Press Z or X while a video plays to show subtitles 0.1 s earlier or later."),
                mini_caps("delay-keys", &["Z", "X"]),
            ),
        ]))
}

fn library(s: &State) -> El {
    let mut rows: Vec<El> = s
        .library
        .folders
        .iter()
        .enumerate()
        .map(|(at, folder)| {
            row()
                .key(format!("settings-folder-{at}"))
                .w_full()
                .py(10.0)
                .gap(10.0)
                .center_y()
                .child(icon(&FOLDER, 15.0).color(rgb(TEXT_FAINT)).a11y_hidden())
                .child(
                    text(folder.to_string_lossy().into_owned())
                        .font(BODY)
                        .color(rgb(TEXT_SOFT))
                        .truncate_fade()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    small_button(
                        "settings-folder-remove",
                        t("Stop watching this folder"),
                        t("Remove"),
                    )
                    .on_press(move |s: &mut State| s.remove_folder(at)),
                )
        })
        .collect();
    if rows.is_empty() {
        rows.push(
            text(t("No folders yet. Add the folders where you keep videos."))
                .font(BODY)
                .color(rgb(TEXT_FAINT))
                .py(14.0),
        );
    }
    let status = if s.library.scanning {
        tf(
            "Scanning… {n} videos found so far",
            &[("n", &s.library.entries.len())],
        )
    } else {
        tf(
            "{n} videos in the library",
            &[("n", &s.library.entries.len())],
        )
    };
    col()
        .w_full()
        .child(heading(t("Watched folders"), Some(status)))
        .child(group(rows))
        .child(
            row()
                .gap(8.0)
                .child(
                    small_button(
                        "settings-add-folder",
                        t("Add a folder to the library"),
                        t("Add folder…"),
                    )
                    .on_press(crate::choose_folder),
                )
                .child(
                    small_button(
                        "settings-rescan",
                        t("Scan the folders again"),
                        t("Scan again"),
                    )
                    .on_press(|s: &mut State| s.library.rescan(s.waker.clone())),
                ),
        )
        .child(heading(t("Downloads"), None))
        .child(group(vec![setting(
            "setting-download-dir",
            t("Save downloads in"),
            s.download_folder()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_else(|| t("No folder").into()),
            small_button(
                "settings-download-dir",
                t("Choose where downloads go"),
                t("Change…"),
            )
            .on_press(crate::choose_download_folder),
        )]))
}

const SHORTCUTS: &[(&str, &[&str])] = &[
    ("Play or pause", &["Space"]),
    ("Skip back / forward", &["←", "→"]),
    ("Skip 10 s", &["J", "L"]),
    ("Skip 30 s", &["Shift", "←"]),
    ("Step one frame", &[",", "."]),
    ("Jump to 0–90%", &["0", "9"]),
    ("Start / end", &["Home", "End"]),
    ("Slower / faster", &["[", "]"]),
    ("Normal speed", &["\\"]),
    ("Volume", &["↑", "↓"]),
    ("Mute", &["M"]),
    ("Subtitles", &["S"]),
    ("Subtitle timing", &["Z", "X"]),
    ("Picture fit", &["A"]),
    ("A-B loop", &["B"]),
    ("Next / previous video", &["N", "P"]),
    ("Queue", &["Q"]),
    ("Repeat", &["R"]),
    ("Shuffle", &["H"]),
    ("Video details", &["I"]),
    ("Fullscreen", &["F"]),
    ("Open videos", &["Ctrl", "O"]),
    ("Start page", &["Ctrl", "H"]),
    ("Library", &["Ctrl", "L"]),
    ("Up a library folder", &["Esc"]),
    ("Open a link", &["Ctrl", "U"]),
    ("Mini player", &["Ctrl", "M"]),
    ("Always on top", &["Ctrl", "T"]),
    ("Save frame", &["Ctrl", "S"]),
    ("Go to time", &["Ctrl", "G"]),
    ("Add bookmark", &["Ctrl", "B"]),
    ("Previous / next bookmark", &["Ctrl", "←", "→"]),
    ("Sound earlier / later", &["Ctrl", "J", "K"]),
    ("Turn the picture", &["Ctrl", "R"]),
    ("Zoom in / out", &["Ctrl", "+", "−"]),
    ("Reset zoom", &["Ctrl", "0"]),
    ("Settings", &["Ctrl", ","]),
];

fn shortcuts() -> El {
    let half = SHORTCUTS.len().div_ceil(2);
    let column = |items: &'static [(&'static str, &'static [&'static str])]| {
        let count = items.len();
        let mut c = col()
            .grow(1.0)
            .min_w(0.0)
            .px(16.0)
            .radius(10.0)
            .continuous_corners()
            .fill(ink(0.03))
            .border_gradient(RIM, ink(0.08), ink(0.05));
        for (at, (what, keys)) in items.iter().enumerate() {
            c = c.child(
                row()
                    .w_full()
                    .h(38.0)
                    .center_y()
                    .child(text(t(what)).font(BODY).color(rgb(TEXT_SOFT)).grow(1.0))
                    .child(mini_caps("keys", keys)),
            );
            if at + 1 < count {
                c = c.child(rule());
            }
        }
        c
    };
    col().w_full().child(heading(t("Keyboard"), None)).child(
        row()
            .w_full()
            .gap(12.0)
            .items_start()
            .child(column(&SHORTCUTS[..half]))
            .child(column(&SHORTCUTS[half..])),
    )
}

/// Whether a newer voidreel is out, with its download, and the switch for looking.
fn update_card(s: &State) -> El {
    let mut rows = Vec::new();
    if let Some(v) = &s.update_available {
        rows.push(setting(
            "setting-update",
            t("A new version is out"),
            tf(
                "voidreel {v} is ready to download. You have {current}.",
                &[("v", v), ("current", &crate::update::CURRENT)],
            ),
            small_button("get-update", t("Download"), t("Download")).on_press(
                |_: &mut State, tx: &mut Tx| {
                    let _ = tx.open_url(crate::update::RELEASES);
                },
            ),
        ));
    }
    rows.push(setting(
        "setting-check-updates",
        t("Check for updates"),
        t("Once a day, ask GitHub whether a newer voidreel is out. Nothing about you is sent."),
        switch("check_updates", t("Check for updates"), s.check_updates),
    ));
    let label = if s.checking_update() {
        t("Checking…")
    } else {
        t("Check now")
    };
    rows.push(setting(
        "setting-check-now",
        t("Check now"),
        tf(
            "Ask GitHub right away. You have voidreel {current}.",
            &[("current", &crate::update::CURRENT)],
        ),
        small_button("check-update-now", t("Check for updates now"), label)
            .on_press(|s: &mut State, _: &mut Tx| s.check_update_now()),
    ));
    col().w_full().max_w(560.0).mt(18.0).child(group(rows))
}

fn about(s: &State) -> El {
    let line = |words: String, color: Tok| {
        text(words)
            .font(BODY)
            .color(rgb(color))
            .align(Align::Center)
            .wrap()
            .max_w(520.0)
    };
    let crashed =
        crate::crash::log_file().is_some_and(|f| f.with_file_name("last-crash.txt").exists());
    let about = col()
        .key("about")
        .w_full()
        .items_center()
        .gap(14.0)
        .pt(12.0)
        .child(line(
            tf("Version {v}", &[("v", &env!("CARGO_PKG_VERSION"))]),
            TEXT,
        ))
        .child(line(t("Made with Rust").into(), TEXT_SOFT))
        .child(
            row()
                .gap(10.0)
                .center_y()
                .py(14.0)
                .child(logo("about-logo", s.logo.as_ref(), 40.0, rgb(TEXT_MUTED)))
                .child(
                    text("voidreel")
                        .font(TextStyle::new(26.0, 500.0).mono().lh(32.0).tracking(-0.4))
                        .color(rgb(TEXT_MUTED)),
                ),
        )
        .child(line(
            t("A small, fast video player for Windows, built with Rust and Rune.").into(),
            TEXT_BODY,
        ))
        .child(el().h(6.0))
        .child(line(
            t("Themes from OpenCode, MIT License, © 2025 opencode").into(),
            TEXT_SOFT,
        ))
        .child(line(t("Interface by Rune, MIT License").into(), TEXT_SOFT))
        .child(line(
            t("Video by Windows Media Foundation").into(),
            TEXT_SOFT,
        ))
        .child(line(t("Typeset in Inter and OpenMono").into(), TEXT_SOFT))
        .child(el().h(6.0))
        .child(line(
            t("Made for watching, not for waiting.").into(),
            TEXT_FAINT,
        ))
        .child(update_card(s));
    if !crashed {
        return about;
    }
    about.child(
        small_button(
            "open-crash-log",
            t("Open the last crash log"),
            t("Open the last crash log"),
        )
        .on_press(|_: &mut State, tx: &mut Tx| {
            if let Some(f) = crate::crash::log_file() {
                let _ = tx.open_path(f.with_file_name("last-crash.txt"));
            }
        }),
    )
}

/// The settings page, filling `w` by `h` points where the app's content usually is.
pub(super) fn page(s: &State, w: f32, h: f32, dark: bool) -> El {
    let wide = w >= NAV_W + NAV_GAP + 420.0;
    let body_w = if wide {
        (w - NAV_W - NAV_GAP - 64.0).min(BODY_MAX)
    } else {
        (w - 48.0).max(280.0)
    };
    let body = match s.settings_tab {
        SettingsTab::Appearance => appearance(s, body_w, dark),
        SettingsTab::Playback => playback(s),
        SettingsTab::Subtitles => subtitles(s),
        SettingsTab::Library => library(s),
        SettingsTab::Shortcuts => shortcuts(),
        SettingsTab::About => about(s),
    };
    let mut header = col().key("settings-header").w_full().gap(4.0).mb(28.0);
    if s.settings_tab != SettingsTab::About {
        header = header
            .child(
                text(s.settings_tab.label())
                    .font(PAGE_TITLE)
                    .color(rgb(TEXT)),
            )
            .child(
                text(tab_about(s.settings_tab))
                    .font(BODY)
                    .color(rgb(TEXT_BODY)),
            );
    }
    let content = col()
        .key(format!("settings-scroll-{}", s.settings_tab.label()))
        .h(h)
        .w(body_w)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(16.0)
        .child(
            col()
                .key("settings-pane")
                .w(body_w)
                .pt(TOP)
                .pb(64.0)
                .child(header)
                .child(body),
        );
    let mut layout = row().key("settings-columns").h(h).gap(NAV_GAP);
    if wide {
        layout = layout.child(nav(s));
    }
    let left = if wide {
        ((w - NAV_W - NAV_GAP - body_w) / 2.0).max(24.0)
    } else {
        24.0
    };
    el().key("settings")
        .role("dialog")
        .label(t("Settings"))
        .size(w, h)
        .fill(rgb(GLASS))
        .child(layout.child(content).absolute(left, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(query: &str) -> Vec<SettingsTab> {
        matches(&State {
            settings_search: rune::TextEdit::new(query),
            ..State::default()
        })
    }

    #[test]
    fn search_finds_sections_by_name_and_by_what_is_in_them() {
        assert_eq!(found("").len(), SettingsTab::ALL.len());
        assert_eq!(found("subtitle"), [SettingsTab::Subtitles]);
        assert_eq!(found("dracula"), [SettingsTab::Appearance]);
        assert_eq!(found("Skip"), [SettingsTab::Playback]);
        assert!(found("zzz").is_empty());
    }
}
