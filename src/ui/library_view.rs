//! The library page: what you were watching, then the watched folders as a searchable,
//! sortable grid of posters.

use super::*;
use crate::{
    choose_folder,
    library::{Sort, View},
};
use rune::text_input;

const GAP: f32 = 16.0;
const MIN_TILE: f32 = 210.0;
const SIDE: f32 = 24.0;

const CARD_W: f32 = 220.0;
/// The Continue watching row's height: title, poster, name and time.
const CONTINUE_H: f32 = 28.0 + CARD_W * 9.0 / 16.0 + 46.0;

/// One video to continue: its poster with the watched part along the bottom, its name, and
/// how much is left.
fn continue_card(at: usize, r: &crate::Resume<'_>) -> El {
    let ph = (CARD_W * 9.0 / 16.0).round();
    let duration = r.entry.and_then(|e| e.duration);
    let name = r.entry.map(|e| e.name.clone()).unwrap_or_else(|| {
        r.path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    let mut poster = el()
        .size(CARD_W, ph)
        .radius(8.0)
        .continuous_corners()
        .clip_rounded(8.0)
        .fill(rgb(GLASS))
        .border_gradient(RIM, ink(0.10), ink(0.04))
        .a11y_hidden();
    if let Some(px) = r.entry.and_then(|e| e.poster.as_ref()) {
        poster = poster.child(el().size(CARD_W, ph).pixels_fit(px, SurfaceFit::Fill));
    } else {
        poster = poster
            .center()
            .child(icon(&PLAY, 22.0).color(rgb(TEXT_FAINT)));
    }
    if let Some(d) = duration.filter(|d| *d > 0.0) {
        let part = (r.at / d).clamp(0.0, 1.0) as f32;
        poster = poster
            .child(
                el().absolute(0.0, ph - 4.0)
                    .size(CARD_W, 4.0)
                    .fill(black(0.55)),
            )
            .child(
                el().absolute(0.0, ph - 4.0)
                    .size(CARD_W * part, 4.0)
                    .fill(rgb(AMBER)),
            );
    }
    poster = poster.child(
        el().absolute(CARD_W / 2.0 - 22.0, ph / 2.0 - 22.0)
            .size(44.0, 44.0)
            .radius(22.0)
            .center()
            .fill(Color::WHITE.alpha(0.92))
            .group_opacity(0.0, 1.0)
            .child(icon(&PLAY, 18.0).color(Color::srgb(0x111111))),
    );
    let left = match duration {
        Some(d) => tf("{time} left", &[("time", &clock((d - r.at).max(0.0)))]),
        None => tf("Stopped at {time}", &[("time", &clock(r.at))]),
    };
    let path = r.path.clone();
    pressable(
        col()
            .key(format!("continue-{at}"))
            .role("button")
            .label(tf("Continue {name}", &[("name", &name)]))
            .w(CARD_W)
            .gap(6.0)
            .hover_group()
            .on_press(move |s: &mut State| s.open_all(vec![path.clone()])),
    )
    .child(poster)
    .child(
        text(name)
            .font(STRONG)
            .color(rgb(TEXT))
            .truncate_fade()
            .w(CARD_W)
            .a11y_hidden(),
    )
    .child(
        text(left)
            .font(DESCRIPTION)
            .color(rgb(TEXT_FAINT))
            .mt(-4.0)
            .a11y_hidden(),
    )
}

/// "Continue watching": the videos with a saved position, newest first.
fn continue_row(s: &State, w: f32) -> Option<El> {
    let items = s.continue_watching();
    if items.is_empty() {
        return None;
    }
    let fit = (((w - 2.0 * SIDE + GAP) / (CARD_W + GAP)).floor() as usize).max(1);
    Some(
        col()
            .key("continue")
            .role("region")
            .label(t("Continue watching"))
            .w_full()
            .h(CONTINUE_H)
            .px(SIDE)
            .gap(10.0)
            .child(text(t("Continue watching")).font(STRONG).color(rgb(TEXT)))
            .child(
                row().gap(GAP).children(
                    items
                        .iter()
                        .take(fit)
                        .enumerate()
                        .map(|(at, r)| continue_card(at, r)),
                ),
            ),
    )
}

/// Tile width and column count for a page `w` points wide.
fn columns(w: f32) -> (f32, usize) {
    let room = (w - 2.0 * SIDE).max(MIN_TILE);
    let cols = (((room + GAP) / (MIN_TILE + GAP)).floor() as usize).max(1);
    ((room - GAP * (cols as f32 - 1.0)) / cols as f32, cols)
}

fn search_field(s: &State) -> El {
    row()
        .key("library-search-box")
        .w(240.0)
        .h(32.0)
        .pl(10.0)
        .gap(6.0)
        .center_y()
        .radius(8.0)
        .continuous_corners()
        .fill(ink(0.06))
        .border_gradient(RIM, ink(0.10), ink(0.06))
        .child(icon(&SEARCH, 14.0).color(rgb(TEXT_FAINT)).a11y_hidden())
        .child(
            text_input(&s.search, BODY)
                .key("library-search")
                .label(t("Search the library"))
                .placeholder(t("Search"), rgb(TEXT_FAINT))
                .color(rgb(TEXT))
                .grow(1.0)
                .min_w(0.0)
                .on_edit(|s: &mut State| &mut s.search),
        )
}

fn sort_chips(s: &State) -> El {
    row()
        .key("library-sort")
        .role("radiogroup")
        .label(t("Sort by"))
        .h(32.0)
        .px(2.0)
        .gap(2.0)
        .center_y()
        .radius(8.0)
        .continuous_corners()
        .fill(ink(0.04))
        .children(Sort::ALL.into_iter().map(|sort| {
            let on = s.library.sort == sort;
            pressable(
                row()
                    .key(format!("sort-{}", sort.label().to_lowercase()))
                    .role("radio")
                    .label(format!("Sort by {}", sort.label().to_lowercase()))
                    .checked(on)
                    .h(28.0)
                    .px(10.0)
                    .center()
                    .radius(6.0)
                    .continuous_corners()
                    .fill(if on { ink(0.10) } else { Color::TRANSPARENT })
                    .hover_fill(ink(0.07))
                    .on_press(move |s: &mut State| s.set_sort(sort)),
            )
            .child(
                text(sort.label())
                    .font(LABEL)
                    .color(if on { rgb(TEXT) } else { rgb(TEXT_MUTED) })
                    .a11y_hidden(),
            )
        }))
}

/// Folders or one grid of every video.
fn view_chips(s: &State) -> El {
    row()
        .key("library-view")
        .role("radiogroup")
        .label(t("Show"))
        .h(32.0)
        .px(2.0)
        .gap(2.0)
        .center_y()
        .radius(8.0)
        .continuous_corners()
        .fill(ink(0.04))
        .children(
            [
                (View::Folders, "view-folders", t("Folders")),
                (View::All, "view-all", t("All videos")),
            ]
            .into_iter()
            .map(|(view, key, label)| {
                let on = s.library.view == view;
                pressable(
                    row()
                        .key(key)
                        .role("radio")
                        .label(label)
                        .checked(on)
                        .h(28.0)
                        .px(10.0)
                        .center()
                        .radius(6.0)
                        .continuous_corners()
                        .fill(if on { ink(0.10) } else { Color::TRANSPARENT })
                        .hover_fill(ink(0.07))
                        .on_press(move |s: &mut State| s.set_library_view(view)),
                )
                .child(
                    text(label)
                        .font(LABEL)
                        .color(if on { rgb(TEXT) } else { rgb(TEXT_MUTED) })
                        .a11y_hidden(),
                )
            }),
        )
}

/// Where you are in the folders, with a way back up, and Play folder.
fn path_bar(s: &State) -> El {
    let lib = &s.library;
    let crumbs = lib.crumbs();
    let last = crumbs.len() - 1;
    let mut bar = row()
        .key("library-path")
        .role("navigation")
        .label(t("Folder"))
        .w_full()
        .h(36.0)
        .px(SIDE)
        .mb(8.0)
        .gap(2.0)
        .center_y();
    if !lib.at_top() {
        bar = bar.child(
            icon_button("library-up", t("Up one folder"), &ARROW_LEFT)
                .help_keys([t("Esc")])
                .mirror_in_rtl()
                .on_press(|s: &mut State| {
                    s.library.up();
                })
                .mr(4.0),
        );
    }
    for (at, (name, place)) in crumbs.into_iter().enumerate() {
        if at > 0 {
            bar = bar.child(
                text("›")
                    .font(BODY)
                    .color(rgb(TEXT_FAINT))
                    .px(2.0)
                    .a11y_hidden(),
            );
        }
        if at == last {
            bar = bar.child(
                text(name)
                    .key("crumb-here")
                    .font(STRONG)
                    .color(rgb(TEXT))
                    .truncate()
                    .min_w(0.0)
                    .px(6.0),
            );
        } else {
            bar = bar.child(
                pressable(
                    row()
                        .key(format!("crumb-{at}"))
                        .role("link")
                        .label(name.clone())
                        .h(28.0)
                        .px(6.0)
                        .center()
                        .radius(6.0)
                        .hover_fill(ink(0.07))
                        .on_press(move |s: &mut State| s.library.go_to(place.clone())),
                )
                .child(
                    text(name)
                        .font(BODY)
                        .color(rgb(TEXT_MUTED))
                        .truncate()
                        .a11y_hidden(),
                ),
            );
        }
    }
    bar = bar.child(el().grow(1.0));
    if lib.here().is_some() && (!lib.dirs.is_empty() || !lib.shown.is_empty()) {
        let fg = rgb(PRIMARY_INK);
        bar = bar.child(
            pressable(
                row()
                    .key("play-folder")
                    .role("button")
                    .label(t("Play folder"))
                    .help(t("Play everything in this folder, in the order shown"))
                    .h(30.0)
                    .px(12.0)
                    .gap(6.0)
                    .center()
                    .radius(6.0)
                    .continuous_corners()
                    .fill(rgb(PRIMARY))
                    .hover_fill(rgb(PRIMARY_HOVER))
                    .press_fill(rgb(PRIMARY_PRESS))
                    .on_press(State::play_folder),
            )
            .child(icon(&PLAY, 13.0).color(fg).a11y_hidden())
            .child(text(t("Play folder")).font(STRONG).color(fg).a11y_hidden()),
        );
    }
    bar
}

fn header(s: &State, w: f32) -> El {
    let narrow = w < 820.0;
    let count = match s.library.entries.len() {
        0 => String::new(),
        1 => t("1 video").into(),
        n => tf("{n} videos", &[("n", &n)]),
    };
    let mut bar = row()
        .key("library-header")
        .w_full()
        .h(64.0)
        .px(SIDE)
        .gap(10.0)
        .center_y()
        .child(logo("library-mark", s.mark.as_ref(), 18.0, rgb(TEXT)))
        .child(text(t("Library")).font(DISPLAY).color(rgb(TEXT)).ml(2.0))
        .child(
            text(count)
                .key("library-count")
                .font(DESCRIPTION)
                .color(rgb(TEXT_FAINT))
                .ml(4.0),
        )
        .child(el().grow(1.0));
    if !s.library.folders.is_empty() {
        bar = bar.child(search_field(s));
        if w >= 640.0 {
            bar = bar.child(view_chips(s));
        }
        if !narrow {
            bar = bar.child(sort_chips(s));
        }
    }
    bar = bar
        .child(
            toggle_button(
                "library-folders",
                t("Watched folders"),
                &FOLDER,
                s.show_folders,
            )
            .on_press(|s: &mut State| s.show_folders = !s.show_folders),
        )
        .child(
            icon_button("library-open", t("Open video"), &PLUS)
                .help_keys([t("Ctrl"), "O"])
                .on_press(choose),
        );
    if s.player.is_some() {
        bar = bar.child(
            icon_button("library-close", t("Back to the video"), &CLOSE)
                .help_keys([t("Esc")])
                .on_press(|s: &mut State| s.show_library = false),
        );
    }
    bar
}

/// The watched folders, with remove buttons, under the folder button.
fn folders_popover(s: &State, w: f32) -> El {
    let rows = s.library.folders.iter().enumerate().map(|(at, folder)| {
        row()
            .key(format!("folder-{at}"))
            .w_full()
            .h(34.0)
            .pl(10.0)
            .gap(8.0)
            .center_y()
            .radius(6.0)
            .hover_fill(ink(0.04))
            .hover_group()
            .child(icon(&FOLDER, 14.0).color(rgb(TEXT_FAINT)).a11y_hidden())
            .child(
                text(folder.to_string_lossy().into_owned())
                    .font(DESCRIPTION)
                    .color(rgb(TEXT_SOFT))
                    .truncate_fade()
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(
                pressable(
                    el().key(format!("folder-remove-{at}"))
                        .role("button")
                        .label(t("Stop watching this folder"))
                        .help(t("Stop watching"))
                        .size(28.0, 28.0)
                        .center()
                        .radius(5.0)
                        .hover_fill(ink(0.08))
                        .on_press(move |s: &mut State| s.remove_folder(at)),
                )
                .child(icon(&CLOSE, 14.0).color(rgb(TEXT_MUTED)).a11y_hidden()),
            )
    });
    let pw = 360.0_f32.min(w - 24.0);
    card(
        col()
            .key("folders")
            .role("dialog")
            .label(t("Watched folders"))
            .absolute(w - pw - 12.0, 58.0)
            .w(pw)
            .px(6.0)
            .py(6.0)
            .gap(1.0),
    )
    .child(menu_heading(t("Watched folders")))
    .children(rows)
    .child(el().h(1.0).w_full().my(4.0).fill(ink(0.08)))
    .child(menu_item("folder-add".into(), t("Add folder…").into(), false).on_press(choose_folder))
    .child(
        menu_item("folder-rescan".into(), t("Scan again").into(), false)
            .on_press(|s: &mut State| s.library.rescan(s.waker.clone())),
    )
}

/// One folder: a little stack of posters from the videos inside, its name and how many.
fn folder_tile(s: &State, at: usize, tw: f32) -> El {
    let lib = &s.library;
    let Some(dir) = lib.dirs.get(at) else {
        return el().size(tw, 10.0);
    };
    let ph = (tw * 9.0 / 16.0).round();
    let lift = 8.0;
    let poster_of = |nth: usize| {
        dir.samples
            .iter()
            .filter_map(|&i| lib.entries[i].poster.as_ref())
            .nth(nth)
    };
    let sheet = |inset: f32, y: f32, alpha: f32, nth: usize| {
        let (w, h) = (tw - 2.0 * inset, ph - lift);
        let mut card = el()
            .absolute(inset, y)
            .size(w, h)
            .radius(8.0)
            .continuous_corners()
            .clip_rounded(8.0)
            .fill(rgb(GLASS))
            .border_gradient(RIM, ink(0.12), ink(0.04))
            .a11y_hidden();
        if let Some(px) = poster_of(nth) {
            card = card
                .child(el().size(w, h).pixels_fit(px, SurfaceFit::Fill))
                .child(el().absolute(0.0, 0.0).size(w, h).fill(black(alpha)));
        }
        card
    };
    let mut front = sheet(0.0, lift, 0.0, 0).box_shadow(drop(2.0, 8.0, 0.3));
    if poster_of(0).is_none() {
        front = front.center().child(icon(&FOLDER, 30.0).color(ink(0.3)));
    }
    front = front
        .child(
            row()
                .absolute(8.0, ph - lift - 28.0)
                .h(20.0)
                .px(7.0)
                .gap(5.0)
                .center()
                .radius(5.0)
                .continuous_corners()
                .fill(black(0.72))
                .child(icon(&FOLDER, 12.0).color(Color::WHITE))
                .child(
                    text(format!("{}", dir.count))
                        .font(FINE_MONO)
                        .color(Color::WHITE),
                ),
        )
        .child(
            el().absolute(0.0, 0.0)
                .size(tw, ph - lift)
                .fill(black(0.18))
                .group_opacity(0.0, 1.0),
        );
    let stack = el()
        .key("folder-stack")
        .size(tw, ph)
        .a11y_hidden()
        .child(sheet(14.0, 0.0, 0.5, 2))
        .child(sheet(7.0, lift / 2.0, 0.3, 1))
        .child(front);
    let count = match dir.count {
        1 => t("1 video").to_owned(),
        n => tf("{n} videos", &[("n", &n)]),
    };
    pressable(
        col()
            .key(format!("dir-{at}"))
            .role("button")
            .label(tf("Open {name}", &[("name", &dir.name)]))
            .w(tw)
            .gap(4.0)
            .hover_group()
            .on_press(move |s: &mut State| s.library.open_dir(at)),
    )
    .child(stack.mb(6.0))
    .child(
        text(dir.name.clone())
            .font(BODY)
            .color(rgb(TEXT))
            .truncate()
            .w(tw)
            .a11y_hidden(),
    )
    .child(
        text(count)
            .font(FINE_MONO)
            .color(rgb(TEXT_FAINT))
            .truncate()
            .w(tw)
            .a11y_hidden(),
    )
}

/// One poster tile.
fn tile(s: &State, at: usize, tw: f32) -> El {
    let Some(entry) = s.library.shown.get(at).map(|&i| &s.library.entries[i]) else {
        return el().size(tw, 10.0);
    };
    let ph = (tw * 9.0 / 16.0).round();
    let mut poster = el()
        .key("poster")
        .size(tw, ph)
        .radius(8.0)
        .continuous_corners()
        .clip_rounded(8.0)
        .fill(rgb(GLASS))
        .border_gradient(RIM, ink(0.10), ink(0.04))
        .a11y_hidden();
    poster = match &entry.poster {
        Some(pixels) => poster.pixels_fit(pixels, SurfaceFit::Fill),
        None => poster.center().child(
            logo("poster-mark", s.mark.as_ref(), 28.0, ink(0.18))
                .absolute((tw - 28.0) / 2.0, (ph - 28.0) / 2.0),
        ),
    };
    if let Some(d) = entry.duration {
        let label = clock(d);
        let bw = 10.0 + 7.0 * label.len() as f32;
        poster = poster.child(
            row()
                .absolute(tw - bw - 8.0, ph - 28.0)
                .size(bw, 20.0)
                .center()
                .radius(5.0)
                .continuous_corners()
                .fill(black(0.72))
                .child(text(label).font(FINE_MONO).color(Color::WHITE)),
        );
    }
    if let Some(done) = s.watched(entry) {
        poster = poster
            .child(el().absolute(0.0, ph - 3.0).size(tw, 3.0).fill(ink(0.18)))
            .child(
                el().absolute(0.0, ph - 3.0)
                    .size((tw * done).max(3.0), 3.0)
                    .fill(rgb(AMBER)),
            );
    }
    // A play button fades in over the poster on hover.
    poster = poster.child(
        el().absolute(0.0, 0.0)
            .size(tw, ph)
            .center()
            .fill(black(0.28))
            .group_opacity(0.0, 1.0)
            .child(
                el().size(44.0, 44.0)
                    .center()
                    .radius(22.0)
                    .fill(Color::WHITE.alpha(0.92))
                    .box_shadow(drop(4.0, 12.0, 0.4))
                    .child(icon(&PLAY, 18.0).color(Color::srgb(0x111111))),
            ),
    );
    let folder = if s.library.browsing() {
        // The path bar already says where these are.
        entry.duration.map(clock).unwrap_or_default()
    } else if entry.folder.is_empty() {
        entry
            .path
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        entry.folder.clone()
    };
    pressable(
        col()
            .key(format!("lib-{at}"))
            .role("button")
            .label(tf("Play {name}", &[("name", &entry.name)]))
            .w(tw)
            .gap(4.0)
            .hover_group()
            .on_press(move |s: &mut State| s.play_from_library(at)),
    )
    .child(poster.mb(6.0))
    .child(
        text(entry.name.clone())
            .font(BODY)
            .color(rgb(TEXT))
            .truncate()
            .w(tw)
            .a11y_hidden(),
    )
    .child(
        text(folder)
            .font(FINE_MONO)
            .color(rgb(TEXT_FAINT))
            .truncate()
            .w(tw)
            .a11y_hidden(),
    )
}

fn empty(title: &'static str, body: String, action: Option<El>) -> El {
    let mut box_ = col()
        .key("library-empty")
        .role("status")
        .label(title)
        .w_full()
        .grow(1.0)
        .center()
        .px(SIDE)
        .child(
            text(title)
                .font(DISPLAY)
                .color(rgb(TEXT))
                .align(Align::Center),
        )
        .child(
            text(body)
                .font(DESCRIPTION)
                .color(rgb(TEXT_BODY))
                .align(Align::Center)
                .wrap()
                .max_w(340.0)
                .mt(4.0),
        );
    if let Some(action) = action {
        box_ = box_.child(action.mt(16.0));
    }
    box_
}

fn add_folder_button() -> El {
    let fg = rgb(PRIMARY_INK);
    pressable(
        row()
            .key("library-add")
            .role("button")
            .label(t("Add folder"))
            .h(32.0)
            .px(12.0)
            .gap(6.0)
            .center()
            .radius(6.0)
            .continuous_corners()
            .fill(rgb(PRIMARY))
            .hover_fill(rgb(PRIMARY_HOVER))
            .press_fill(rgb(PRIMARY_PRESS))
            .border_gradient(RIM, ink(0.25), black(0.08))
            .box_shadow(drop(1.0, 2.0, 0.36))
            .on_press(choose_folder),
    )
    .child(icon(&PLUS, 16.0).color(fg).a11y_hidden())
    .child(text(t("Add folder")).font(STRONG).color(fg).a11y_hidden())
}

pub(super) fn page(s: &State, w: f32, h: f32) -> El {
    let lib = &s.library;
    let mut page = col()
        .key("library")
        .role("main")
        .label(t("Library"))
        .absolute(0.0, 0.0)
        .size(w, h)
        .fill(rgb(PAGE))
        .child(header(s, w));
    if lib.scanning {
        let status = if lib.entries.is_empty() {
            t("Looking for videos…").to_owned()
        } else {
            tf(
                "Reading videos… {done} of {n}",
                &[
                    ("done", &lib.described.min(lib.entries.len())),
                    ("n", &lib.entries.len()),
                ],
            )
        };
        page = page.child(
            text(status)
                .key("library-status")
                .role("status")
                .font(FINE_MONO)
                .color(rgb(TEXT_FAINT))
                .px(SIDE)
                .mt(-8.0)
                .mb(8.0),
        );
    }
    page = if lib.folders.is_empty() {
        page.child(empty(
            t("Build your library"),
            "Add the folders where you keep videos. voidreel finds every video inside them and \
             keeps the grid up to date each time it starts."
                .into(),
            Some(add_folder_button()),
        ))
    } else if lib.entries.is_empty() && !lib.scanning {
        page.child(empty(
            t("No videos found"),
            t("These folders have no videos voidreel can play. Add another folder or scan again.")
                .into(),
            Some(add_folder_button()),
        ))
    } else if lib.browsing() && lib.dirs.is_empty() && lib.shown.is_empty() && !lib.scanning {
        page.child(path_bar(s)).child(empty(
            t("No videos here"),
            t("This folder has no videos voidreel can play.").into(),
            None,
        ))
    } else if lib.shown.is_empty() && !lib.query.is_empty() {
        page.child(empty(
            t("No matches"),
            tf(
                "Nothing in the library matches “{query}”.",
                &[("query", &lib.query.trim())],
            ),
            None,
        ))
    } else {
        let (tw, cols) = columns(w);
        let th = (tw * 9.0 / 16.0).round() + 6.0 + 4.0 + 18.0 + 4.0 + 12.0;
        let browsing = lib.browsing();
        // What you were watching sits above the grid at the top, while there is room and no
        // search.
        let mut continuing = false;
        if lib.query.is_empty()
            && lib.at_top()
            && h >= 560.0
            && let Some(row) = continue_row(s, w)
        {
            page = page.child(row);
            continuing = true;
        }
        if browsing {
            page = page.child(path_bar(s).mt(if continuing { 8.0 } else { 0.0 }));
        } else if continuing {
            page = page.child(
                text(t("All videos"))
                    .font(STRONG)
                    .color(rgb(TEXT))
                    .px(SIDE)
                    .pt(8.0)
                    .pb(10.0),
            );
        }
        let dirs = lib.dirs.len();
        page.child(
            col()
                .key("library-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .scroll_edge_fade(16.0)
                .child(
                    col()
                        .key("library-grid")
                        .w_full()
                        .px(SIDE)
                        .pt(4.0)
                        .pb(SIDE)
                        .gap(GAP)
                        .virtual_grid(
                            dirs + lib.shown.len(),
                            (tw, th),
                            // Folders come first, then videos. Tiles are keyed by position;
                            // `version` re-keys them whenever the search, order or folder
                            // changes.
                            move |_: &State, at| {
                                if at < dirs {
                                    format!("dir-{at}").into()
                                } else {
                                    format!("lib-{}", at - dirs).into()
                                }
                            },
                            move |s: &State, at| {
                                if at < dirs {
                                    folder_tile(s, at, tw)
                                } else {
                                    tile(s, at - dirs, tw)
                                }
                            },
                        )
                        .virtual_grid_cols(cols)
                        .virtual_rows_version((lib.version, cols)),
                ),
        )
    };
    if s.show_folders {
        page = page.child(folders_popover(s, w));
    }
    page
}
