use crate::i18n::{t, tf};
mod icons;
mod library_view;
mod settings_view;
pub(crate) mod setup_view;

use crate::picture::Knob;
use crate::theme;
use crate::{
    Fit, Menu, RATES, SLEEP_CHOICES, SUB_SIZES, State, choose, choose_folder, choose_playlist,
    choose_subtitles, playback::clock, queue::Repeat, rate_label, save_playlist_dialog,
};
use icons::*;
use rune::{
    Align, BackdropBlur, Color, Cursor, Cx, Drag, El, Icon, Image, Phase, Player, PlayerState,
    ScrollSpec, Shadow, Spring, SpringPair, SurfaceFit, TextStyle, Tx, col, el, icon, row, text,
    text_input,
};
use std::path::PathBuf;

/// A color role, resolved against the current theme when drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tok {
    Page,
    Stage,
    Glass,
    Overlay,
    Text,
    TextSoft,
    TextMuted,
    TextBody,
    TextFaint,
    Primary,
    PrimaryHover,
    PrimaryPress,
    PrimaryInk,
    Accent,
}

// Surfaces: the page, the stage behind the picture, and raised glass.
const PAGE: Tok = Tok::Page;
const STAGE: Tok = Tok::Stage;
const GLASS: Tok = Tok::Glass;
const OVERLAY: Tok = Tok::Overlay;

// Ink.
const TEXT: Tok = Tok::Text;
const TEXT_SOFT: Tok = Tok::TextSoft;
const TEXT_MUTED: Tok = Tok::TextMuted;
const TEXT_BODY: Tok = Tok::TextBody;
const TEXT_FAINT: Tok = Tok::TextFaint;

// Primary action: the theme's strongest ink as a solid button, one per view.
const PRIMARY: Tok = Tok::Primary;
const PRIMARY_HOVER: Tok = Tok::PrimaryHover;
const PRIMARY_PRESS: Tok = Tok::PrimaryPress;
const PRIMARY_INK: Tok = Tok::PrimaryInk;
/// The theme's one accent: the played part of the timeline, what is switched on, and keyboard
/// focus. Nothing else is colored.
const AMBER: Tok = Tok::Accent;
// Keycaps, type and motion tokens shared with the Anomaly kit.
const RIM: f32 = 0.5;
const CAP_H: f32 = 18.0;
const PRESS_SCALE: f32 = 0.97;
const POP_PRESS: SpringPair = SpringPair::new(Spring::new(0.14, 0.0), Spring::new(0.22, 0.0));

const STRONG: TextStyle = TextStyle::new(13.0, 530.0).lh(20.0).tracking(-0.04);
const HEADLINE: TextStyle = TextStyle::new(22.0, 600.0).lh(28.0).tracking(-0.35);
const DISPLAY: TextStyle = TextStyle::new(18.0, 600.0).lh(24.0).tracking(-0.22);
const BODY: TextStyle = TextStyle::new(13.0, 440.0).lh(18.0);
const DESCRIPTION: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);
const LABEL: TextStyle = TextStyle::new(11.0, 530.0).lh(14.0).tracking(0.02);
const CAP: TextStyle = TextStyle::new(10.5, 530.0).lh(12.0).tracking(0.04);
const MONO: TextStyle = TextStyle::new(11.5, 400.0).mono().lh(12.0).tracking(0.01);
const FINE_MONO: TextStyle = TextStyle::new(10.5, 400.0).mono().lh(12.0).tracking(0.01);

fn rgb(tok: Tok) -> Color {
    let p = theme::get();
    let hex = match tok {
        Tok::Page => p.bg,
        Tok::Stage => theme::mix(p.bg, 0x000000, if theme::is_dark() { 0.55 } else { 0.85 }),
        Tok::Glass | Tok::Overlay => p.panel,
        Tok::Text => p.text,
        Tok::TextSoft => theme::mix(p.text, p.body, 0.35),
        Tok::TextMuted | Tok::TextBody => p.body,
        Tok::TextFaint => p.faint,
        Tok::Primary => p.text,
        Tok::PrimaryHover => theme::mix(p.text, p.bg, 0.12),
        Tok::PrimaryPress => theme::mix(p.text, p.bg, 0.22),
        Tok::PrimaryInk => p.bg,
        Tok::Accent => p.accent,
    };
    Color::srgb(hex)
}

/// The theme's ink at `alpha`: washes, hairlines and tracks that read on light and dark pages.
fn ink(alpha: f32) -> Color {
    Color::srgb(theme::get().text).alpha(alpha)
}

fn black(alpha: f32) -> Color {
    Color::BLACK.alpha(alpha)
}

/// A drop shadow that falls straight down from the overhead light, softer on light themes.
fn drop(y: f32, blur: f32, alpha: f32) -> Shadow {
    let alpha = if theme::is_dark() { alpha } else { alpha * 0.4 };
    Shadow {
        y,
        blur,
        color: black(alpha),
        ..Shadow::default()
    }
}

/// A floating glass card: popovers, the queue, the info panel.
fn card(el: El) -> El {
    el.radius(12.0)
        .continuous_corners()
        .fill(rgb(OVERLAY).alpha(0.97))
        .backdrop_blur(18.0)
        .border_gradient(RIM, ink(0.15), ink(0.09))
        .box_shadow(drop(16.0, 40.0, 0.5))
        .box_shadow(drop(4.0, 10.0, 0.36))
        .box_shadow(drop(1.0, 2.0, 0.42))
}

/// Keyboard-only amber ring, pointer cursor and the kit's tactile press.
fn pressable(el: El) -> El {
    el.focusable(true)
        .keyboard_focus_only()
        .focus_ring(2.0, 0.0, rgb(AMBER))
        .cursor(Cursor::Pointer)
        .press_scale(PRESS_SCALE)
        .press_motion(POP_PRESS.enter, POP_PRESS.exit)
}

/// A ghost toolbar button: no surface until the pointer arrives, when a quiet wash and
/// brighter glyph answer in the same frame. `on` lights the glyph amber.
fn toggle_button(key: &'static str, name: &'static str, image: &'static Icon, on: bool) -> El {
    let fg = if on { rgb(AMBER) } else { rgb(TEXT) };
    let rest = if on { rgb(AMBER) } else { rgb(TEXT_MUTED) };
    pressable(
        el().key(key)
            .size(32.0, 32.0)
            .center()
            .radius(6.0)
            .continuous_corners()
            .role("button")
            .label(name)
            .help(name)
            .fill(Color::TRANSPARENT)
            .hover_fill(ink(0.06))
            .press_fill(ink(0.10))
            .hover_group()
            .press_color(fg),
    )
    .child(icon(image, 16.0).color(rest).group_color(fg).a11y_hidden())
}

fn icon_button(key: &'static str, name: &'static str, image: &'static Icon) -> El {
    toggle_button(key, name, image, false)
}

/// The leading action of the transport: the kit's matte off-white primary.
fn primary_button(key: &'static str, name: &'static str, image: &'static Icon) -> El {
    pressable(
        el().key(key)
            .size(32.0, 32.0)
            .center()
            .radius(6.0)
            .continuous_corners()
            .role("button")
            .label(name)
            .help(name)
            .fill(rgb(PRIMARY))
            .hover_fill(rgb(PRIMARY_HOVER))
            .press_fill(rgb(PRIMARY_PRESS))
            .border_gradient(RIM, ink(0.25), black(0.08))
            .box_shadow(drop(1.0, 2.0, 0.36)),
    )
    .child(icon(image, 16.0).color(rgb(PRIMARY_INK)).a11y_hidden())
}

/// A ghost button that shows a short value (the playback speed) instead of a glyph.
fn value_button(key: &'static str, name: &'static str, value: String, on: bool) -> El {
    pressable(
        row()
            .key(key)
            .h(32.0)
            .min_w(36.0)
            .px(7.0)
            .center()
            .radius(6.0)
            .continuous_corners()
            .role("button")
            .label(name)
            .help(name)
            .hover_fill(ink(0.06))
            .press_fill(ink(0.10)),
    )
    .child(
        text(value)
            .font(MONO)
            .color(if on { rgb(AMBER) } else { rgb(TEXT_MUTED) })
            .a11y_hidden(),
    )
}

/// Miniature keycaps for a shortcut hint: translucent caps with a half-point inner rim.
fn mini_caps(key: &'static str, keys: &[&str]) -> El {
    let rim = Shadow {
        spread: 0.5,
        color: ink(0.05),
        inset: true,
        ..Shadow::default()
    };
    row()
        .key(key)
        .gap(2.0)
        .center_y()
        .a11y_hidden()
        .children(keys.iter().enumerate().map(move |(at, legend)| {
            let shown = if legend.chars().count() == 1 {
                legend.to_uppercase()
            } else {
                (*legend).to_owned()
            };
            row()
                .key(format!("{key}-{at}"))
                .min_w(CAP_H)
                .h(CAP_H)
                .px(4.0)
                .center()
                .radius(4.0)
                .continuous_corners()
                .fill(ink(0.07))
                .box_shadow(rim)
                .child(text(shown).font(CAP).color(rgb(TEXT_MUTED)))
        }))
}

/// The voidreel mark at `size` points in `ink`. Until the image has decoded (or in tests, where
/// no image cache exists) the slot keeps its size so nothing around it moves.
fn logo(key: &'static str, image: Option<&Image>, size: f32, ink: Color) -> El {
    let slot = el().key(key).size(size, size).a11y_hidden();
    match image {
        Some(image) => slot
            .pixels_fit(image.pixels(), SurfaceFit::Fit)
            .pixels_tint(ink),
        None => slot,
    }
}

/// The one way to start, in the kit's primary tone, with its shortcut beside it.
fn open_button() -> El {
    let fg = rgb(PRIMARY_INK);
    pressable(
        row()
            .key("open")
            .role("button")
            .label(t("Open video"))
            .help(t("Open video"))
            .help_keys([t("Ctrl"), "O"])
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
            .on_press(choose),
    )
    .child(icon(&FOLDER, 16.0).color(fg).a11y_hidden())
    .child(text(t("Open video")).font(STRONG).color(fg).a11y_hidden())
}

/// Recently opened files, newest first, as quiet rows under the open button.
fn recent_list(s: &State, room: usize) -> Option<El> {
    if room == 0 || s.recent.is_empty() {
        return None;
    }
    let rows = s.recent.iter().take(room).enumerate().map(|(at, path)| {
        let full = PathBuf::from(path);
        let name = full
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone());
        let folder = full
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        pressable(
            row()
                .key(format!("recent-{at}"))
                .role("button")
                .label(tf("Open {name}", &[("name", &name)]))
                .w_full()
                .h(30.0)
                .px(10.0)
                .gap(10.0)
                .center_y()
                .radius(6.0)
                .continuous_corners()
                .hover_fill(ink(0.05))
                .press_fill(ink(0.08))
                .on_press(move |s: &mut State| s.open(full.clone())),
        )
        .child(
            text(name)
                .font(DESCRIPTION)
                .color(rgb(TEXT_SOFT))
                .truncate()
                .shrink()
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(el().grow(1.0))
        .child(
            text(folder)
                .font(FINE_MONO)
                .color(rgb(TEXT_FAINT))
                .truncate_fade()
                .max_w(150.0)
                .a11y_hidden(),
        )
    });
    Some(
        col()
            .key("recent")
            .w(360.0)
            .max_w_full()
            .mt(28.0)
            .gap(2.0)
            .child(
                text(t("Recent"))
                    .font(LABEL)
                    .color(rgb(TEXT_FAINT))
                    .px(10.0)
                    .mb(4.0),
            )
            .children(rows),
    )
}

fn welcome(s: &State, h: f32) -> El {
    let error = s.error();
    let title = if error.is_some() {
        t("Can't open video")
    } else {
        t("Open a video to start")
    };
    let description = error.unwrap_or(t(
        "Drop files or a folder anywhere in the window, or choose them from your computer.",
    ));
    let footnote = text(t("H.264 / AAC MP4 plays best"))
        .absolute(20.0, h - 28.0)
        .font(FINE_MONO)
        .color(rgb(TEXT_FAINT));
    let mut empty = col()
        .key("empty")
        .role("status")
        .label(title)
        .w_full()
        .px(24.0)
        .items_center()
        .child(logo("logo", s.logo.as_ref(), 88.0, ink(0.9)).mb(18.0))
        .child(
            text(title)
                .key("title")
                .font(HEADLINE)
                .color(rgb(TEXT))
                .align(Align::Center),
        )
        .child(
            text(description)
                .key("description")
                .font(DESCRIPTION)
                .color(rgb(TEXT_BODY))
                .align(Align::Center)
                .wrap()
                .max_w(320.0)
                .mt(4.0),
        )
        .child(
            row()
                .key("footer")
                .gap(10.0)
                .center_y()
                .mt(16.0)
                .child(open_button())
                .child(mini_caps("hint", &[t("Ctrl"), "O"])),
        )
        .child(
            row()
                .gap(4.0)
                .mt(10.0)
                .child(welcome_link(
                    "welcome-library",
                    t("Add a folder to your library"),
                    &LIBRARY,
                    choose_folder,
                ))
                .child(welcome_link(
                    "welcome-link",
                    t("Open a link"),
                    &LINK,
                    crate::open_link_dialog,
                )),
        );
    let room = (((h - 420.0) / 32.0).floor().max(0.0) as usize).min(5);
    if error.is_none()
        && let Some(list) = recent_list(s, room)
    {
        empty = empty.child(list);
    }
    col()
        .key("welcome")
        .w_full()
        .h_full()
        .fill(rgb(PAGE))
        .center()
        .child(empty)
        .child(footnote)
}

fn fraction(x: f32, width: f32, knob: f32) -> f32 {
    ((x - knob / 2.0) / (width - knob)).clamp(0.0, 1.0)
}

/// A quiet 4 pt track with a small round knob in the same ink as its fill. `band` marks a span
/// of the track (the A-B loop) in a fainter accent; `ticks` mark points on it (bookmarks).
fn slider(
    key: &'static str,
    width: f32,
    height: f32,
    (track, knob): (f32, f32),
    progress: f32,
    color: Color,
    (band, ticks): (Option<(f32, f32)>, &[f32]),
) -> El {
    let p = progress.clamp(0.0, 1.0);
    let x = (width - knob) * p;
    let track_y = (height - track) / 2.0;
    let knob_y = (height - knob) / 2.0;
    let mut slider = el()
        .key(key)
        .role("slider")
        .size(width, height)
        .focusable(true)
        .keyboard_focus_only()
        .focus_ring(2.0, 0.0, rgb(AMBER))
        .cursor(Cursor::Pointer)
        .child(
            el().size(width, track)
                .absolute(0.0, track_y)
                .radius(track / 2.0)
                .fill(ink(0.16))
                .a11y_hidden(),
        );
    if let Some((a, b)) = band {
        let (a, b) = (a.clamp(0.0, 1.0) * width, b.clamp(0.0, 1.0) * width);
        slider = slider.child(
            el().size((b - a).max(2.0), 8.0)
                .absolute(a, (height - 8.0) / 2.0)
                .radius(2.0)
                .fill(rgb(AMBER).alpha(0.28))
                .a11y_hidden(),
        );
    }
    slider = slider.child(
        el().size(x + knob / 2.0, track)
            .absolute(0.0, track_y)
            .radius(track / 2.0)
            .fill(color)
            .a11y_hidden(),
    );
    // Bookmarks sit over the track but under the knob.
    for &at in ticks {
        slider = slider.child(
            el().size(3.0, track + 6.0)
                .absolute(
                    at.clamp(0.0, 1.0) * (width - knob) + knob / 2.0 - 1.5,
                    track_y - 3.0,
                )
                .radius(1.5)
                .fill(rgb(TEXT).alpha(0.85))
                .box_shadow(drop(0.5, 1.0, 0.4))
                .a11y_hidden(),
        );
    }
    slider.child(
        el().size(knob, knob)
            .absolute(x, knob_y)
            .radius(knob / 2.0)
            .continuous_corners()
            .fill(color)
            .box_shadow(drop(0.5, 1.5, 0.35))
            .a11y_hidden(),
    )
}

fn timeline(s: &State, width: f32, height: f32, time: f64, duration: f64) -> El {
    const KNOB: f32 = 14.0;
    // Thin while watching, thicker under the pointer so it's easy to hit.
    let active = s.hover.is_some() || s.scrub.is_some();
    let (track, knob) = if active { (6.0, KNOB) } else { (4.0, 12.0) };
    if duration <= 0.0 {
        return el()
            .key("timeline")
            .size(width, height)
            .center()
            .a11y_hidden()
            .child(
                el().size(width, 4.0)
                    .radius(2.0)
                    .fill(ink(0.14))
                    .a11y_hidden(),
            );
    }
    let band = s.loop_a.map(|a| {
        let b = s.loop_b.unwrap_or(a);
        ((a / duration) as f32, (b / duration) as f32)
    });
    slider(
        "timeline",
        width,
        height,
        (track, knob),
        (time / duration) as f32,
        rgb(AMBER),
        (
            band,
            &s.marks()
                .iter()
                .map(|m| (m / duration) as f32)
                .collect::<Vec<_>>(),
        ),
    )
    .label(t("Playback position"))
    .range_value(time, 0.0, duration)
    .range_step(5.0)
    .a11y_value(format!("{} of {}", clock(time), clock(duration)))
    .on_step(|s: &mut State, steps, _| s.skip(steps as f64 * 5.0))
    .on_set_value(|s: &mut State, value, _| {
        if let Some(p) = &s.player {
            p.seek(value);
        }
    })
    .on_pointer_move_local(move |s: &mut State, e, _| {
        s.hover = Some(fraction(e.x, width, KNOB));
        s.want_preview();
    })
    .on_hover_change(|s: &mut State, over, _| {
        if !over {
            s.hover = None;
        }
    })
    .on_drag(move |s: &mut State, d: &mut Drag, tx| {
        let Some(p) = &s.player else { return };
        let t = f64::from(fraction(d.x, width, KNOB)) * duration;
        match d.phase {
            Phase::Down | Phase::Move => {
                if d.phase == Phase::Down {
                    d.data = p.time() as f32;
                }
                s.scrub = Some(t);
                s.hover = Some(fraction(d.x, width, KNOB));
                p.seek_fast(t);
                tx.instant();
            }
            Phase::Up => {
                s.scrub = None;
                p.seek(if d.cancelled() { f64::from(d.data) } else { t });
            }
        }
    })
}

/// The frame and time under the pointer, floating above the timeline.
fn hover_preview(s: &State, duration: f64, x: f32, bottom: f32, w: f32) -> Option<El> {
    let f = s.hover?;
    if duration <= 0.0 {
        return None;
    }
    let time = f64::from(f) * duration;
    let frame = s.preview.as_ref().and_then(|strip| {
        let n = strip.len();
        if n == 0 {
            return None;
        }
        let at = ((f * n as f32) as usize).min(n - 1);
        // The nearest decoded frame, looking outward from the one under the pointer.
        (0..n).find_map(|d| {
            [at.checked_sub(d), Some(at + d)]
                .into_iter()
                .flatten()
                .filter_map(|i| strip.frame(i))
                .find(|t| t.is_ready())
        })
    });
    let (pw, ph) = (176.0, 99.0);
    let mut tip = col()
        .key("preview")
        .a11y_hidden()
        .items_center()
        .gap(6.0)
        .px(4.0)
        .py(4.0);
    let has_frame = frame.is_some();
    if let Some(frame) = frame {
        tip = tip.child(
            el().size(pw, ph)
                .radius(6.0)
                .continuous_corners()
                .clip_rounded(6.0)
                .fill(black(1.0))
                .pixels_fit(frame.pixels(), SurfaceFit::Fit),
        );
    }
    tip = tip.child(text(clock(time)).font(MONO).color(rgb(TEXT)).mb(2.0));
    let (tw, th) = if has_frame {
        (pw + 8.0, ph + 34.0)
    } else {
        (64.0, 26.0)
    };
    let left = (x - tw / 2.0).clamp(8.0, (w - tw - 8.0).max(8.0));
    Some(card(tip.absolute(left, bottom - th - 10.0).w(tw)))
}

fn volume(s: &State, width: f32) -> El {
    const KNOB: f32 = 8.0;
    let value = if s.muted { 0.0 } else { s.volume };
    slider(
        "volume",
        width,
        24.0,
        (4.0, KNOB),
        value,
        rgb(TEXT),
        (None, &[]),
    )
    .label(t("Volume"))
    .range_value(value as f64, 0.0, 1.0)
    .range_step(0.05)
    .a11y_value(format!("{:.0}%", value * 100.0))
    .on_step(|s: &mut State, n, _| s.set_volume(s.volume + n as f32 * 0.05))
    .on_set_value(|s: &mut State, value, _| s.set_volume(value as f32))
    .on_drag(move |s: &mut State, d: &mut Drag, _| s.set_volume(fraction(d.x, width, KNOB)))
}

/// Height of the title line above the timeline.
const NAME_H: f32 = 22.0;
/// Height of the timeline's hit area.
const TIMELINE_H: f32 = 18.0;
/// How far the shade behind the controls reaches above them, fading into the picture.
const SHADE: f32 = 72.0;

/// Where the transport's contents sit for a window size: (x, y, width, height). The shade
/// behind them spans the whole width and reaches `SHADE` higher.
fn transport_frame(w: f32, h: f32, full: bool) -> (f32, f32, f32, f32) {
    let compact = w < 560.0;
    let side = match (full, compact) {
        (_, true) => 12.0,
        (true, false) => 32.0,
        (false, false) => 20.0,
    };
    let foot = if compact {
        6.0
    } else if full {
        16.0
    } else {
        10.0
    };
    let bar_h = name_h(full) + TIMELINE_H + 2.0 + 36.0 + foot;
    (side, h - bar_h, w - 2.0 * side, bar_h)
}

/// The file name shows above the timeline only in fullscreen: in a window the title bar has it.
fn name_h(full: bool) -> f32 {
    if full { NAME_H + 4.0 } else { 0.0 }
}

/// The top of the timeline inside the transport.
fn timeline_top(bar_y: f32, full: bool) -> f32 {
    bar_y + name_h(full)
}

/// The transport: title, timeline and buttons over a shade that melts into the foot of the
/// picture, with no box around them.
fn controls(s: &State, p: &Player, w: f32, h: f32, full: bool) -> El {
    let compact = w < 560.0;
    let roomy = w >= 700.0;
    let (side, bar_y, inner_w, bar_h) = transport_frame(w, h, full);
    let gap = if compact { 2.0 } else { 4.0 };
    let duration = p
        .duration()
        .filter(|d| d.is_finite() && *d > 0.0)
        .unwrap_or_default();
    let time = s.scrub.unwrap_or_else(|| p.time()).clamp(0.0, duration);
    let (action, symbol) = match p.state() {
        PlayerState::Ended => (t("Replay"), &REPLAY),
        _ if p.is_playing() => (t("Pause"), &PAUSE),
        _ => (t("Play"), &PLAY),
    };
    let mute = if s.muted || s.volume == 0.0 {
        icon_button("mute", t("Unmute"), &MUTED)
    } else if s.volume < 0.5 {
        icon_button("mute", t("Mute"), &VOLUME_LOW)
    } else {
        icon_button("mute", t("Mute"), &VOLUME_HIGH)
    };
    let screen = if full {
        icon_button("fullscreen", t("Exit fullscreen"), &COLLAPSE)
    } else {
        icon_button("fullscreen", t("Fullscreen"), &EXPAND)
    };
    let total = if duration > 0.0 {
        clock(duration)
    } else {
        String::from("--:--")
    };
    let many = s.queue.len() > 1;

    // Left: playing, moving through the video, sound and the time.
    let mut left = row().items_center().gap(gap).child(
        primary_button("play", action, symbol)
            .help_keys([t("Space")])
            .on_press(State::toggle),
    );
    if many && roomy {
        left = left.child(
            icon_button("previous", t("Previous video"), &PREVIOUS)
                .help_keys(["P"])
                .on_press(|s: &mut State| s.skip_file(-1)),
        );
    }
    if !compact {
        left = left
            .child(
                icon_button("back", t("Skip back"), &BACK)
                    .help_keys(["←"])
                    .on_press(|s: &mut State| s.skip(-s.skip_secs)),
            )
            .child(
                icon_button("forward", t("Skip forward"), &FORWARD)
                    .help_keys(["→"])
                    .on_press(|s: &mut State| s.skip(s.skip_secs)),
            );
    }
    if many && roomy {
        left = left.child(
            icon_button("next", t("Next video"), &NEXT)
                .help_keys(["N"])
                .on_press(|s: &mut State| s.skip_file(1)),
        );
    }
    left = left
        .child(mute.on_press(State::mute).help_keys(["M"]))
        .child(volume(s, if compact { 48.0 } else { 72.0 }))
        .child(
            row()
                .key("time")
                .items_center()
                .ml(if compact { 4.0 } else { 10.0 })
                .child(text(clock(time)).font(MONO).color(rgb(TEXT)))
                .child(
                    text(format!(" / {total}"))
                        .font(MONO)
                        .color(rgb(TEXT_FAINT)),
                ),
        );

    // Right: how it looks and what's around it.
    let mut right = row().items_center().gap(gap);
    if roomy {
        let subs_on = p.active_text_track().is_some();
        right = right
            .child(
                toggle_button("subtitles", t("Audio and subtitles"), &SUBTITLES, subs_on)
                    .help_keys(["S"])
                    .on_press(|s: &mut State| s.menu = flip(s.menu, Menu::Subtitles)),
            )
            .child(
                value_button(
                    "speed",
                    t("Playback speed"),
                    rate_label(s.rate),
                    s.rate != 1.0,
                )
                .help_keys(["[", "]"])
                .on_press(|s: &mut State| s.menu = flip(s.menu, Menu::Speed)),
            )
            .child(
                toggle_button(
                    "marks",
                    t("Bookmarks and go to time"),
                    &BOOKMARK,
                    !s.marks().is_empty(),
                )
                .help_keys([t("Ctrl"), "G"])
                .on_press(|s: &mut State| s.menu = flip(s.menu, Menu::Marks)),
            )
            .child(
                toggle_button(
                    "picture",
                    t("Picture"),
                    &PICTURE,
                    s.fit != Fit::Contain || !s.view.is_identity() || !s.adjust.is_identity(),
                )
                .help_keys(["A"])
                .on_press(|s: &mut State| {
                    s.menu = match s.menu {
                        Some(Menu::Picture | Menu::Adjust) => None,
                        _ => Some(Menu::Picture),
                    }
                }),
            )
            .child(el().w(1.0).h(18.0).mx(4.0).fill(ink(0.14)).a11y_hidden())
            .child(
                toggle_button(
                    "mini-toggle",
                    t("Mini player"),
                    &MINI_PLAYER,
                    s.mini.is_some(),
                )
                .help_keys([t("Ctrl"), "M"])
                .on_press(|s: &mut State, tx: &mut Tx| s.toggle_mini(tx)),
            )
            .child(
                toggle_button("queue-toggle", t("Play queue"), &QUEUE, s.show_queue)
                    .help_keys(["Q"])
                    .on_press(|s: &mut State| s.show_queue = !s.show_queue),
            )
            .child(
                icon_button("library-toggle", t("Library"), &LIBRARY)
                    .help_keys([t("Ctrl"), "L"])
                    .on_press(State::toggle_library),
            );
    }
    right = right
        .child(
            icon_button("open", t("Open video"), &FOLDER)
                .help_keys([t("Ctrl"), "O"])
                .on_press(choose),
        )
        .child(
            screen
                .help_keys(["F"])
                .on_press(|_: &mut State, tx: &mut Tx| tx.toggle_full_screen()),
        );
    let buttons = row()
        .w_full()
        .h(36.0)
        .items_center()
        .child(left)
        .child(el().grow(1.0).min_w(8.0))
        .child(right);

    // The file name sits above the timeline, where the eye already is.
    let title = match s.name.as_deref().filter(|_| full) {
        Some(name) => text(name)
            .key("name")
            .font(BODY)
            .color(rgb(TEXT))
            .truncate_fade()
            .help_when_truncated(name)
            .w(inner_w)
            .h(NAME_H),
        None => el().h(0.0),
    };
    let shade = rgb(STAGE);
    col()
        .key("controls")
        // Media controls and the timeline stay left to right in every language.
        .dir(rune::Direction::Ltr)
        .on_hover_change(|s: &mut State, over, _| {
            s.over_controls = over;
            s.show_controls();
        })
        .on_focus_within_change(|s: &mut State, focused, _| s.controls_focused = focused)
        .absolute(0.0, bar_y - SHADE)
        .size(w, bar_h + SHADE)
        .pt(SHADE)
        .px(side)
        .linear_gradient(
            std::f32::consts::PI,
            [
                (0.0, shade.alpha(0.0)),
                (0.35, shade.alpha(0.45)),
                (0.7, shade.alpha(0.78)),
                (1.0, shade.alpha(0.9)),
            ],
        )
        .child(title)
        .child(el().h(if full { 4.0 } else { 0.0 }))
        .child(timeline(s, inner_w, TIMELINE_H, time, duration))
        .child(el().h(2.0))
        .child(buttons)
}

/// While the controls are hidden, a hairline along the foot of the window keeps the place.
fn progress_line(p: &Player, w: f32, h: f32) -> El {
    let duration = p.duration().filter(|d| d.is_finite() && *d > 0.0);
    let f = duration.map_or(0.0, |d| (p.time() / d).clamp(0.0, 1.0) as f32);
    el().key("progress-line")
        .a11y_hidden()
        .absolute(0.0, h - 2.0)
        .size(w, 2.0)
        .fill(ink(0.10))
        .child(el().size(w * f, 2.0).fill(rgb(AMBER).alpha(0.8)))
}

fn flip(open: Option<Menu>, menu: Menu) -> Option<Menu> {
    (open != Some(menu)).then_some(menu)
}

/// One choice in a popover: a check for the current value, then its label.
fn menu_item(key: String, label: String, checked: bool) -> El {
    pressable(
        row()
            .key(key)
            .role("menuitemradio")
            .label(label.clone())
            .checked(checked)
            .w_full()
            .h(30.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(6.0)
            .continuous_corners()
            .hover_fill(ink(0.06))
            .press_fill(ink(0.1)),
    )
    .child(
        el().size(16.0, 16.0)
            .center()
            .a11y_hidden()
            .children(checked.then(|| icon(&CHECK, 14.0).color(rgb(AMBER)))),
    )
    .child(
        text(label)
            .font(BODY)
            .color(if checked { rgb(TEXT) } else { rgb(TEXT_SOFT) })
            .truncate()
            .min_w(0.0)
            .a11y_hidden(),
    )
}

fn menu_heading(label: &'static str) -> El {
    text(label)
        .font(LABEL)
        .color(rgb(TEXT_FAINT))
        .px(8.0)
        .pt(6.0)
        .pb(4.0)
}

fn stepper(key: &'static str, label: String, minus: El, plus: El) -> El {
    row()
        .key(key)
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .child(text(label).font(BODY).color(rgb(TEXT_SOFT)).grow(1.0))
        .child(minus)
        .child(plus)
}

fn small_button(key: &'static str, name: &'static str, legend: &'static str) -> El {
    pressable(
        row()
            .key(key)
            .role("button")
            .label(name)
            .help(name)
            .h(24.0)
            .min_w(28.0)
            .px(6.0)
            .center()
            .radius(5.0)
            .continuous_corners()
            .fill(ink(0.06))
            .hover_fill(ink(0.1))
            .press_fill(ink(0.14)),
    )
    .child(text(legend).font(MONO).color(rgb(TEXT_SOFT)).a11y_hidden())
}

/// Bookmarks listed in their menu before it scrolls.
const MARKS_SHOWN: usize = 6;

fn knob_key(knob: Knob) -> &'static str {
    match knob {
        Knob::Brightness => "brightness",
        Knob::Contrast => "contrast",
        Knob::Saturation => "saturation",
        Knob::Hue => "hue",
    }
}

fn knob_key_less(knob: Knob) -> &'static str {
    match knob {
        Knob::Brightness => "brightness-less",
        Knob::Contrast => "contrast-less",
        Knob::Saturation => "saturation-less",
        Knob::Hue => "hue-less",
    }
}

fn knob_key_more(knob: Knob) -> &'static str {
    match knob {
        Knob::Brightness => "brightness-more",
        Knob::Contrast => "contrast-more",
        Knob::Saturation => "saturation-more",
        Knob::Hue => "hue-more",
    }
}

fn menu_divider() -> El {
    el().h(1.0).w_full().my(4.0).fill(ink(0.08)).a11y_hidden()
}

/// A menu row that opens another page of the menu; `on` marks a page whose settings are
/// changed.
fn menu_link(key: &'static str, label: &'static str, on: bool) -> El {
    menu_page_row(
        key,
        label,
        on.then(|| el().size(6.0, 6.0).radius(3.0).fill(rgb(AMBER))),
    )
}

/// A menu row that goes back to the page before.
fn menu_back(key: &'static str, label: &'static str) -> El {
    menu_page_row(
        key,
        label,
        Some(
            icon(&ARROW_LEFT, 14.0)
                .color(rgb(TEXT_MUTED))
                .mirror_in_rtl(),
        ),
    )
}

fn menu_page_row(key: &'static str, label: &'static str, mark: Option<El>) -> El {
    pressable(
        row()
            .key(key)
            .role("menuitem")
            .label(label)
            .w_full()
            .h(30.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(6.0)
            .continuous_corners()
            .hover_fill(ink(0.06))
            .press_fill(ink(0.1)),
    )
    .child(el().size(16.0, 16.0).center().a11y_hidden().children(mark))
    .child(
        text(label)
            .font(BODY)
            .color(rgb(TEXT_SOFT))
            .grow(1.0)
            .a11y_hidden(),
    )
}

/// A small icon button in a menu row; `on` shows it pressed.
fn small_icon(key: &'static str, name: &'static str, image: &'static Icon, on: bool) -> El {
    pressable(
        row()
            .key(key)
            .role("button")
            .label(name)
            .help(name)
            .h(24.0)
            .w(30.0)
            .center()
            .radius(5.0)
            .continuous_corners()
            .fill(if on {
                rgb(AMBER).alpha(0.18)
            } else {
                ink(0.06)
            })
            .hover_fill(ink(0.1))
            .press_fill(ink(0.14)),
    )
    .child(
        icon(image, 15.0)
            .color(if on { rgb(AMBER) } else { rgb(TEXT_SOFT) })
            .a11y_hidden(),
    )
}

/// One choice in a row of small choices (subtitle sizes, the sleep timer).
fn chip(key: impl Into<String>, legend: String, name: String, on: bool) -> El {
    pressable(
        row()
            .key(key.into())
            .role("radio")
            .label(name)
            .checked(on)
            .h(24.0)
            .min_w(30.0)
            .px(6.0)
            .center()
            .radius(5.0)
            .continuous_corners()
            .fill(if on {
                rgb(AMBER).alpha(0.18)
            } else {
                ink(0.06)
            })
            .hover_fill(ink(0.1)),
    )
    .child(
        text(legend)
            .font(MONO)
            .color(if on { rgb(AMBER) } else { rgb(TEXT_SOFT) })
            .a11y_hidden(),
    )
}

/// The popover for the open menu, above the right end of the transport.
fn menu_panel(s: &State, p: &Player, w: f32, h: f32, full: bool) -> Option<El> {
    let menu = s.menu?;
    let (bar_x, bar_y, bar_w, _) = transport_frame(w, h, full);
    let mut panel = col()
        .key("menu")
        .role("menu")
        .w(240.0)
        .px(6.0)
        .py(6.0)
        .gap(1.0);
    match menu {
        Menu::Speed => {
            panel = panel
                .label(t("Playback speed"))
                .child(menu_heading(t("Speed")));
            for &rate in RATES {
                let label = rate_label(rate);
                let key = format!("rate-{}", label.trim_end_matches('×'));
                panel = panel.child(
                    menu_item(key, label, (s.rate - rate).abs() < 0.001).on_press(
                        move |s: &mut State| {
                            s.set_rate(rate);
                            s.menu = None;
                        },
                    ),
                );
            }
            let heading = match (s.sleep, s.sleep_left()) {
                (Some(_), Some(left)) => tf("Sleep timer · {n} min left", &[("n", &left)]),
                (Some(_), None) => t("Sleep timer · end of video").to_owned(),
                (None, _) => t("Sleep timer").to_owned(),
            };
            let chosen = s.sleep_choice();
            let mut chips = row()
                .key("sleep")
                .role("radiogroup")
                .label(t("Sleep timer"))
                .w_full()
                .h(32.0)
                .px(8.0)
                .gap(4.0)
                .center_y()
                .child(
                    chip(
                        "sleep-off",
                        t("Off").into(),
                        t("Sleep timer off").into(),
                        chosen.is_none(),
                    )
                    .on_press(|s: &mut State| s.set_sleep(None)),
                );
            for &choice in SLEEP_CHOICES {
                let (key, legend, name) = match choice {
                    Some(m) => (
                        format!("sleep-{m}"),
                        m.to_string(),
                        tf("Pause in {n} minutes", &[("n", &m)]),
                    ),
                    None => (
                        "sleep-end".to_owned(),
                        t("End").to_owned(),
                        t("Pause at the end of this video").to_owned(),
                    ),
                };
                chips = chips.child(
                    chip(key, legend, name, chosen == Some(choice))
                        .on_press(move |s: &mut State| s.set_sleep(Some(choice))),
                );
            }
            panel = panel
                .child(menu_divider())
                .child(
                    text(heading)
                        .font(LABEL)
                        .color(rgb(TEXT_FAINT))
                        .px(8.0)
                        .pt(6.0)
                        .pb(4.0),
                )
                .child(chips);
        }
        Menu::Picture => {
            panel = panel.label(t("Picture")).child(menu_heading(t("Picture")));
            for fit in Fit::ALL {
                panel = panel.child(
                    menu_item(
                        format!("fit-{}", fit.label()),
                        fit.label().into(),
                        s.fit == fit,
                    )
                    .on_press(move |s: &mut State| s.set_fit(fit)),
                );
            }
            panel = panel
                .child(menu_divider())
                .child(
                    row()
                        .key("turn")
                        .w_full()
                        .h(32.0)
                        .px(8.0)
                        .gap(4.0)
                        .center_y()
                        .child(text(t("Turn")).font(BODY).color(rgb(TEXT_SOFT)).grow(1.0))
                        .child(
                            small_icon("turn-left", t("Turn left"), &ROTATE_LEFT, false)
                                .help_keys([t("Ctrl"), t("Shift"), "R"])
                                .on_press(|s: &mut State| s.turn(-1)),
                        )
                        .child(
                            small_icon("turn-right", t("Turn right"), &ROTATE_RIGHT, false)
                                .help_keys([t("Ctrl"), "R"])
                                .on_press(|s: &mut State| s.turn(1)),
                        )
                        .child(
                            small_icon("mirror", t("Mirror"), &MIRROR, s.view.mirror)
                                .on_press(State::toggle_mirror),
                        ),
                )
                .child(stepper(
                    "zoom",
                    tf("Zoom {z}", &[("z", &s.view.zoom_label())]),
                    small_button("zoom-out", t("Zoom out"), "−")
                        .help_keys([t("Ctrl"), "−"])
                        .on_press(|s: &mut State| s.zoom(-1)),
                    small_button("zoom-in", t("Zoom in"), "+")
                        .help_keys([t("Ctrl"), "+"])
                        .on_press(|s: &mut State| s.zoom(1)),
                ))
                .child(
                    menu_link("adjust-open", t("Adjust colour…"), !s.adjust.is_identity())
                        .on_press(|s: &mut State| s.menu = Some(Menu::Adjust)),
                );
        }
        Menu::Adjust => {
            panel = panel
                .label(t("Adjust colour"))
                .child(
                    menu_back("adjust-back", t("Picture"))
                        .on_press(|s: &mut State| s.menu = Some(Menu::Picture)),
                )
                .child(menu_divider());
            for knob in Knob::ALL {
                let (name, less, more) = match knob {
                    Knob::Brightness => (t("Brightness"), t("Darker"), t("Brighter")),
                    Knob::Contrast => (t("Contrast"), t("Less contrast"), t("More contrast")),
                    Knob::Saturation => (t("Saturation"), t("Less colour"), t("More colour")),
                    Knob::Hue => (t("Hue"), t("Shift hue left"), t("Shift hue right")),
                };
                panel = panel.child(stepper(
                    knob_key(knob),
                    format!("{name}  {}", s.adjust.label(knob)),
                    small_button(knob_key_less(knob), less, "−")
                        .on_press(move |s: &mut State| s.nudge_adjust(knob, -1)),
                    small_button(knob_key_more(knob), more, "+")
                        .on_press(move |s: &mut State| s.nudge_adjust(knob, 1)),
                ));
            }
            panel = panel.child(menu_divider()).child(
                menu_item("adjust-reset".into(), t("Reset colour").into(), false)
                    .on_press(State::reset_adjust),
            );
        }
        Menu::Marks => {
            let marks = s.marks();
            let time = p.time();
            panel = panel
                .label(t("Bookmarks"))
                .child(menu_heading(t("Go to time")))
                .child(
                    row().key("goto").w_full().h(34.0).px(8.0).child(
                        row()
                            .w_full()
                            .h(30.0)
                            .px(8.0)
                            .center_y()
                            .radius(6.0)
                            .continuous_corners()
                            .fill(ink(0.05))
                            .border_gradient(RIM, ink(0.14), ink(0.08))
                            .child(
                                text_input(&s.goto_input, MONO)
                                    .key("goto-input")
                                    .label(t("Go to time"))
                                    .placeholder("1:23", rgb(TEXT_FAINT))
                                    .color(rgb(TEXT))
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .on_edit(|s: &mut State| &mut s.goto_input)
                                    .on_submit(|s: &mut State, _: &mut Tx| {
                                        let text = s.goto_input.text.clone();
                                        s.go_to(&text);
                                    }),
                            ),
                    ),
                )
                .child(menu_heading(t("Bookmarks")))
                .child(
                    menu_item(
                        "mark-add".into(),
                        tf("Bookmark {time}", &[("time", &clock(time))]),
                        false,
                    )
                    .help_keys([t("Ctrl"), "B"])
                    .on_press(State::add_bookmark),
                );
            if marks.is_empty() {
                panel = panel.child(
                    text(t(
                        "Bookmarks show on the timeline. Ctrl+← and Ctrl+→ jump between them.",
                    ))
                    .font(DESCRIPTION)
                    .color(rgb(TEXT_FAINT))
                    .wrap()
                    .px(8.0)
                    .py(6.0),
                );
            } else {
                let rows = marks.iter().enumerate().map(|(at, &mark)| {
                    pressable(
                        row()
                            .key(format!("mark-{at}"))
                            .role("button")
                            .label(tf("Go to {time}", &[("time", &clock(mark))]))
                            .w_full()
                            .h(30.0)
                            .pl(32.0)
                            .pr(2.0)
                            .center_y()
                            .radius(6.0)
                            .continuous_corners()
                            .hover_fill(ink(0.06))
                            .press_fill(ink(0.1))
                            .hover_group()
                            .on_press(move |s: &mut State| s.seek_to(mark)),
                    )
                    .child(
                        text(clock(mark))
                            .font(MONO)
                            .color(rgb(TEXT_SOFT))
                            .grow(1.0)
                            .a11y_hidden(),
                    )
                    .child(
                        pressable(
                            el().key(format!("mark-remove-{at}"))
                                .role("button")
                                .label(tf(
                                    "Remove the bookmark at {time}",
                                    &[("time", &clock(mark))],
                                ))
                                .size(26.0, 26.0)
                                .center()
                                .radius(5.0)
                                .hover_fill(ink(0.08))
                                .group_opacity(0.0, 1.0)
                                .on_press(move |s: &mut State| s.remove_bookmark(at)),
                        )
                        .child(icon(&CLOSE, 13.0).color(rgb(TEXT_MUTED)).a11y_hidden()),
                    )
                });
                panel = panel.child(
                    col()
                        .key("mark-list")
                        .w_full()
                        .h(marks.len().min(MARKS_SHOWN) as f32 * 31.0)
                        .gap(1.0)
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .children(rows),
                );
            }
        }
        Menu::Subtitles => {
            let active = p.active_text_track();
            panel = panel
                .label(t("Audio and subtitles"))
                .child(menu_heading(t("Audio")));
            // A choice only when there is one to make.
            if s.audio_tracks.len() > 1 {
                for (at, track) in s.audio_tracks.iter().enumerate() {
                    panel = panel.child(
                        menu_item(
                            format!("audio-{at}"),
                            crate::tracks::label(at, track),
                            s.audio_track == at,
                        )
                        .on_press(move |s: &mut State| s.choose_audio_track(at)),
                    );
                }
            }
            panel = panel
                .child(stepper(
                    "audio-delay",
                    tf(
                        "Sound delay {d}",
                        &[("d", &crate::tracks::delay_label(s.audio_delay))],
                    ),
                    small_button("audio-earlier", t("Play the sound earlier"), "−")
                        .help_keys([t("Ctrl"), "J"])
                        .on_press(|s: &mut State| s.nudge_audio_delay(-1)),
                    small_button("audio-later", t("Play the sound later"), "+")
                        .help_keys([t("Ctrl"), "K"])
                        .on_press(|s: &mut State| s.nudge_audio_delay(1)),
                ))
                .child(el().h(1.0).w_full().my(4.0).fill(ink(0.08)))
                .child(menu_heading(t("Subtitles")))
                .child(
                    menu_item("sub-off".into(), t("Off").into(), active.is_none())
                        .on_press(|s: &mut State| s.select_subtitles(None)),
                );
            for track in &s.subs {
                let id = track.id;
                panel = panel.child(
                    menu_item(format!("sub-{id}"), track.label.clone(), active == Some(id))
                        .on_press(move |s: &mut State| s.select_subtitles(Some(id))),
                );
            }
            panel = panel
                .child(
                    menu_item("sub-add".into(), t("Add subtitle file…").into(), false)
                        .on_press(choose_subtitles),
                )
                .child(el().h(1.0).w_full().my(4.0).fill(ink(0.08)))
                .child(stepper(
                    "sub-delay",
                    tf("Delay {s} s", &[("s", &format!("{:+.1}", s.sub_delay))]),
                    small_button("sub-earlier", t("Show subtitles earlier"), "−")
                        .help_keys(["Z"])
                        .on_press(|s: &mut State| s.shift_subtitles(-0.1)),
                    small_button("sub-later", t("Show subtitles later"), "+")
                        .help_keys(["X"])
                        .on_press(|s: &mut State| s.shift_subtitles(0.1)),
                ))
                .child(
                    row()
                        .key("sub-size")
                        .w_full()
                        .h(32.0)
                        .px(8.0)
                        .gap(4.0)
                        .center_y()
                        .child(text(t("Size")).font(BODY).color(rgb(TEXT_SOFT)).grow(1.0))
                        .children(SUB_SIZES.iter().map(|&(size, legend)| {
                            let on = (s.sub_size - size).abs() < 0.01;
                            pressable(
                                row()
                                    .key(format!("sub-size-{legend}"))
                                    .role("radio")
                                    .label(tf("Subtitle size {size}", &[("size", &legend)]))
                                    .checked(on)
                                    .h(24.0)
                                    .min_w(28.0)
                                    .px(6.0)
                                    .center()
                                    .radius(5.0)
                                    .continuous_corners()
                                    .fill(if on {
                                        rgb(AMBER).alpha(0.18)
                                    } else {
                                        ink(0.06)
                                    })
                                    .hover_fill(ink(0.1))
                                    .on_press(move |s: &mut State| s.set_sub_size(size)),
                            )
                            .child(
                                text(legend)
                                    .font(MONO)
                                    .color(if on { rgb(AMBER) } else { rgb(TEXT_SOFT) })
                                    .a11y_hidden(),
                            )
                        })),
                );
        }
    }
    let right = bar_x + bar_w - 8.0;
    let rows = match menu {
        Menu::Speed => RATES.len() as f32 + 2.2,
        Menu::Picture => Fit::ALL.len() as f32 + 3.3,
        Menu::Adjust => 5.6,
        Menu::Subtitles => {
            let tracks = if s.audio_tracks.len() > 1 {
                s.audio_tracks.len()
            } else {
                0
            };
            s.subs.len() as f32 + 4.2 + tracks as f32 + 2.3
        }
        Menu::Marks => {
            let n = s.marks().len();
            3.3 + if n == 0 {
                1.5
            } else {
                n.min(MARKS_SHOWN) as f32
            }
        }
    };
    let height = 12.0 + 26.0 + rows * 31.0;
    let room = bar_y - 16.0;
    let top = (bar_y - 8.0 - height).max(8.0);
    if height > room {
        // A short window: the menu scrolls instead of running over the controls.
        panel = panel.h(room.max(80.0)).scroll(ScrollSpec {
            stick_bottom: false,
        });
    }
    Some(card(panel.absolute((right - 240.0).max(8.0), top)))
}

/// Height of a row in the queue (with 1 pt between rows).
const QUEUE_ROW: f32 = 36.0;

/// The queue, as a panel down the right of the window.
fn queue_panel(s: &State, w: f32, bottom: f32) -> El {
    let pw = 300.0_f32.min(w - 24.0);
    let (repeat_icon, repeat_name) = match s.repeat {
        Repeat::Off => (&REPEAT, t("Repeat: off")),
        Repeat::All => (&REPEAT, t("Repeat: all")),
        Repeat::One => (&REPEAT_ONE, t("Repeat: this video")),
    };
    let header = row()
        .key("queue-header")
        .w_full()
        .h(40.0)
        .pl(12.0)
        .pr(4.0)
        .gap(2.0)
        .center_y()
        .child(text(t("Up next")).font(STRONG).color(rgb(TEXT)))
        .child(
            text(match s.queue.len() {
                1 => t("1 video").to_owned(),
                n => tf("{n} videos", &[("n", &n)]),
            })
            .font(DESCRIPTION)
            .color(rgb(TEXT_FAINT))
            .ml(6.0)
            .truncate()
            .min_w(0.0)
            .grow(1.0),
        )
        .child(icon_button("playlist-open", t("Open playlist"), &FOLDER).on_press(choose_playlist))
        .children((!s.queue.is_empty()).then(|| {
            icon_button("playlist-save", t("Save as playlist"), &SAVE)
                .on_press(save_playlist_dialog)
        }))
        .child(
            toggle_button("shuffle", t("Shuffle"), &SHUFFLE, s.shuffle)
                .help_keys(["H"])
                .on_press(State::toggle_shuffle),
        )
        .child(
            toggle_button("repeat", repeat_name, repeat_icon, s.repeat != Repeat::Off)
                .help_keys(["R"])
                .on_press(State::cycle_repeat),
        )
        .child(
            icon_button("queue-close", t("Close queue"), &CLOSE)
                .help_keys(["Q"])
                .on_press(|s: &mut State| s.show_queue = false),
        );
    let len = s.queue.len();
    let items = s.queue.iter().enumerate().map(|(at, path)| {
        let current = at == s.index && s.player.is_some();
        let dragged = s.queue_drag.is_some_and(|(from, _)| from == at);
        // Where a dragged row would land: a line above or below this one.
        let drop_line = s.queue_drag.and_then(|(from, to)| {
            (to == at && from != at).then_some(if to < from { 0.0 } else { QUEUE_ROW - 2.0 })
        });
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        pressable(
            row()
                .key(format!("queue-{at}"))
                .role("button")
                .label(tf("Play {name}", &[("name", &name)]))
                .w_full()
                .h(QUEUE_ROW)
                .pl(10.0)
                .pr(2.0)
                .gap(10.0)
                .center_y()
                .radius(6.0)
                .continuous_corners()
                .fill(if dragged {
                    ink(0.12)
                } else if current {
                    ink(0.06)
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(ink(0.06))
                .press_fill(ink(0.1))
                .hover_group()
                .on_press(move |s: &mut State| s.play_index(at)),
        )
        .children(drop_line.map(|y| {
            el().absolute(0.0, y)
                .w_full()
                .h(2.0)
                .radius(1.0)
                .fill(rgb(AMBER))
                .a11y_hidden()
        }))
        .child(
            el().key(format!("queue-grip-{at}"))
                .size(14.0, 28.0)
                .ml(-6.0)
                .mr(-6.0)
                .center()
                .cursor(Cursor::Grab)
                .help(t("Drag to reorder"))
                .a11y_hidden()
                .group_opacity(0.0, 1.0)
                .child(icon(&GRIP, 14.0).color(rgb(TEXT_FAINT)))
                .on_drag(move |s: &mut State, d: &mut Drag, _| {
                    let to = (at as f32 + (d.dy / (QUEUE_ROW + 1.0)).round())
                        .clamp(0.0, len.saturating_sub(1) as f32)
                        as usize;
                    match d.phase {
                        Phase::Down | Phase::Move => s.queue_drag = Some((at, to)),
                        Phase::Up => {
                            s.queue_drag = None;
                            if !d.cancelled() {
                                s.move_in_queue(at, to);
                            }
                        }
                    }
                }),
        )
        .child(
            el().size(3.0, 16.0)
                .radius(1.5)
                .fill(if current {
                    rgb(AMBER)
                } else {
                    Color::TRANSPARENT
                })
                .a11y_hidden(),
        )
        .child(
            text(format!("{:>2}", at + 1))
                .font(FINE_MONO)
                .color(rgb(TEXT_FAINT))
                .a11y_hidden(),
        )
        .child(
            text(name)
                .font(DESCRIPTION)
                .color(if current { rgb(TEXT) } else { rgb(TEXT_SOFT) })
                .truncate()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(
            pressable(
                el().key(format!("queue-remove-{at}"))
                    .role("button")
                    .label(t("Remove from queue"))
                    .size(28.0, 28.0)
                    .center()
                    .radius(5.0)
                    .hover_fill(ink(0.08))
                    .group_opacity(0.0, 1.0)
                    .on_press(move |s: &mut State| s.remove_from_queue(at)),
            )
            .child(icon(&CLOSE, 14.0).color(rgb(TEXT_MUTED)).a11y_hidden()),
        )
    });
    let body = if s.queue.is_empty() {
        col().key("queue-empty").w_full().px(16.0).py(16.0).child(
            text(t("Open several videos or a folder to fill the queue."))
                .font(DESCRIPTION)
                .color(rgb(TEXT_BODY))
                .wrap(),
        )
    } else {
        col()
            .key("queue-list")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .px(6.0)
            .pb(6.0)
            .gap(1.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .children(items)
    };
    card(
        col()
            .key("queue")
            .role("region")
            .label(t("Play queue"))
            .absolute(w - pw - 12.0, 12.0)
            .size(pw, (bottom - 24.0).max(120.0)),
    )
    .child(header)
    .child(el().h(1.0).w_full().fill(ink(0.08)))
    .child(body)
}

/// Details of the open video, top left.
fn info_panel(s: &State, p: &Player) -> El {
    let mut rows: Vec<(&str, String)> = Vec::new();
    if let Some(name) = &s.name {
        rows.push((t("File"), name.clone()));
    }
    if let Some(dir) = s.path.as_ref().and_then(|p| p.parent()) {
        rows.push((t("Folder"), dir.to_string_lossy().into_owned()));
    }
    if let Some((w, h)) = p.natural_size() {
        rows.push((t("Picture"), format!("{w} × {h}")));
    }
    if let Some(d) = p.duration().filter(|d| d.is_finite()) {
        rows.push((t("Length"), clock(d)));
    }
    if let Some(fps) = p.frame_duration().filter(|f| *f > 0.0) {
        rows.push((t("Frame rate"), format!("{:.3} fps", 1.0 / fps)));
    }
    rows.push((
        t("Sound"),
        match p.has_sound() {
            Some(true) => t("Yes").into(),
            Some(false) => t("No audio track").into(),
            None => t("Checking…").into(),
        },
    ));
    if let Some(bytes) = s
        .path
        .as_ref()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| m.len())
    {
        let size = match bytes {
            b if b >= 1 << 30 => format!("{:.2} GB", b as f64 / (1u64 << 30) as f64),
            b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
            b => format!("{} KB", b.div_ceil(1024)),
        };
        rows.push((t("Size"), size));
    }
    rows.push((t("Speed"), rate_label(s.rate)));
    rows.push((t("Fit"), s.fit.label().into()));
    card(
        col()
            .key("info")
            .role("dialog")
            .label(t("Video details"))
            .absolute(12.0, 12.0)
            .w(320.0)
            .px(14.0)
            .py(14.0)
            .gap(6.0),
    )
    .child(
        row()
            .w_full()
            .center_y()
            .mb(4.0)
            .child(text(t("Details")).font(STRONG).color(rgb(TEXT)).grow(1.0))
            .child(mini_caps("info-hint", &["I"])),
    )
    .children(rows.into_iter().map(|(label, value)| {
        row()
            .w_full()
            .gap(12.0)
            .child(text(label).font(DESCRIPTION).color(rgb(TEXT_FAINT)).w(76.0))
            .child(
                text(value)
                    .font(DESCRIPTION)
                    .color(rgb(TEXT_SOFT))
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            )
    }))
}

/// The active subtitle cue, centred above the transport (or near the foot of the picture when
/// the transport is hidden).
fn caption(s: &State, cue: String, w: f32, h: f32, bottom: f32) -> El {
    let size = (h * 0.042).clamp(16.0, 44.0) * s.sub_size;
    let style = TextStyle::new(size, 560.0).lh(size * 1.28);
    let lines: Vec<String> = cue.lines().map(str::to_owned).collect();
    let line_h = size * 1.28 + 8.0;
    let total = line_h * lines.len() as f32;
    col()
        .key("caption")
        .role("status")
        .label(cue.replace('\n', " "))
        .absolute(0.0, bottom - total - 12.0)
        .w(w)
        .items_center()
        .gap(2.0)
        .children(lines.into_iter().map(move |line| {
            el().px(size * 0.4)
                .py(3.0)
                .radius(6.0)
                .continuous_corners()
                .fill(black(0.62))
                .max_w(w * 0.9)
                .a11y_hidden()
                .child(
                    text(line)
                        .font(style)
                        .color(Color::WHITE)
                        .align(Align::Center)
                        .wrap(),
                )
        }))
}

fn toast(message: &str, w: f32) -> El {
    card(
        row()
            .key("toast")
            .role("status")
            .label(message.to_owned())
            .h(34.0)
            .px(14.0)
            .center()
            .max_w((w - 32.0).max(120.0)),
    )
    .child(
        text(message.to_owned())
            .font(DESCRIPTION)
            .color(rgb(TEXT))
            .truncate()
            .a11y_hidden(),
    )
}

/// Videos being saved from links, stacked in the bottom-left corner.
fn downloads_panel(s: &State, w: f32, bottom: f32) -> El {
    use crate::download::State as D;
    let card_w = (w - 32.0).min(320.0);
    let rows: Vec<El> = s
        .downloads
        .iter()
        .map(|d| {
            let id = d.id;
            let (line, color) = match &d.state {
                D::Running => (d.detail.clone(), TEXT_FAINT),
                D::Done(_) => (t("Saved").to_owned(), TEXT_FAINT),
                D::Failed(why) => (why.clone(), TEXT_SOFT),
            };
            let mut actions = row().gap(4.0).center_y();
            actions = match &d.state {
                D::Running => actions.child(
                    icon_button("download-cancel", t("Cancel download"), &CLOSE)
                        .on_press(move |s: &mut State| s.cancel_download(id)),
                ),
                D::Done(path) => {
                    let path = path.clone();
                    actions
                        .child(
                            icon_button("download-play", t("Play"), &PLAY)
                                .on_press(move |s: &mut State| s.play_download(id)),
                        )
                        .child(
                            icon_button("download-show", t("Show in folder"), &FOLDER).on_press(
                                move |_: &mut State, tx: &mut Tx| {
                                    let _ = tx.reveal_path(&path);
                                },
                            ),
                        )
                        .child(
                            icon_button("download-dismiss", t("Dismiss"), &CLOSE)
                                .on_press(move |s: &mut State| s.dismiss_download(id)),
                        )
                }
                D::Failed(_) => actions.child(
                    icon_button("download-dismiss", t("Dismiss"), &CLOSE)
                        .on_press(move |s: &mut State| s.dismiss_download(id)),
                ),
            };
            let bar = el().w_full().h(3.0).radius(1.5).fill(ink(0.08)).child(
                el().w((card_w - 28.0).max(0.0) * (d.percent / 100.0).clamp(0.0, 1.0))
                    .h(3.0)
                    .radius(1.5)
                    .fill(rgb(if matches!(d.state, D::Failed(_)) {
                        TEXT_FAINT
                    } else {
                        AMBER
                    })),
            );
            col()
                .key(format!("download-{id}"))
                .role("group")
                .label(format!("{}: {line}", d.title))
                .w_full()
                .gap(6.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(icon(&DOWNLOAD, 14.0).color(rgb(TEXT_FAINT)).a11y_hidden())
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .gap(2.0)
                                .child(
                                    text(d.title.clone())
                                        .font(STRONG)
                                        .color(rgb(TEXT))
                                        .truncate(),
                                )
                                .child(text(line).font(DESCRIPTION).color(rgb(color)).truncate()),
                        )
                        .child(actions),
                )
                .children((d.state == D::Running).then_some(bar))
        })
        .collect();
    let n = rows.len() as f32;
    let h = n * 62.0 + 20.0;
    card(
        col()
            .key("downloads")
            .role("region")
            .label(t("Downloads"))
            .absolute(16.0, (bottom - h - 16.0).max(16.0))
            .w(card_w)
            .px(14.0)
            .py(10.0)
            .gap(12.0),
    )
    .children(rows)
}

/// What floats highest in the window while files are dragged over it.
fn drop_overlay(s: &State, w: f32, h: f32) -> El {
    let card = col()
        .key("drop")
        .role("status")
        .label(t("Drop to play"))
        .items_center()
        .px(28.0)
        .py(24.0)
        .radius(12.0)
        .continuous_corners()
        .fill(rgb(OVERLAY).alpha(0.98))
        .backdrop_blur(14.0)
        .border_gradient(RIM, rgb(AMBER).alpha(0.35), ink(0.10))
        .box_shadow(drop(24.0, 60.0, 0.56))
        .box_shadow(drop(8.0, 20.0, 0.38))
        .box_shadow(drop(1.0, 2.0, 0.42))
        .child(logo("drop-logo", s.logo_active.as_ref(), 72.0, rgb(TEXT)).mb(14.0))
        .child(text(t("Drop to play")).font(DISPLAY).color(rgb(TEXT)))
        .child(
            text(t(
                "Videos and folders join the queue. Subtitle files attach to the open video.",
            ))
            .font(DESCRIPTION)
            .color(rgb(TEXT_BODY))
            .align(Align::Center)
            .wrap()
            .max_w(260.0)
            .mt(4.0),
        );
    el().key("drop-overlay")
        .absolute(0.0, 0.0)
        .size(w, h)
        .center()
        .fill(rgb(PAGE).alpha(0.72))
        .backdrop_blur(6.0)
        .child(card)
}

/// The rectangle the picture fills for the chosen fit: the whole window, or the largest box of a
/// forced ratio, centred.
/// The smallest blur that makes Rune run the backdrop pass the colour matrix rides on.
const GRADE_SIGMA: f32 = 0.5;

/// Where the picture itself shows in the window, after letterboxing, turning, zoom and pan,
/// clipped to the window: (x, y, width, height). The video element is `vw` by `vh`.
fn shown_picture(
    s: &State,
    p: &Player,
    vw: f32,
    vh: f32,
    w: f32,
    h: f32,
    fit: SurfaceFit,
) -> (f32, f32, f32, f32) {
    let (cw, ch) = match (fit, p.natural_size()) {
        (SurfaceFit::Fit, Some((nw, nh))) if nw > 0 && nh > 0 => {
            let r = nw as f32 / nh as f32;
            if vw / vh > r {
                (vh * r, vh)
            } else {
                (vw, vw / r)
            }
        }
        _ => (vw, vh),
    };
    let view = s.view;
    let (cw, ch) = if view.sideways() { (ch, cw) } else { (cw, ch) };
    let (cw, ch) = (cw * view.zoom, ch * view.zoom);
    let (cx, cy) = (w / 2.0 + view.pan.0 * w, h / 2.0 + view.pan.1 * h);
    let (x0, y0) = ((cx - cw / 2.0).max(0.0), (cy - ch / 2.0).max(0.0));
    let (x1, y1) = ((cx + cw / 2.0).min(w), (cy + ch / 2.0).min(h));
    (x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

fn picture_rect(fit: Fit, w: f32, h: f32) -> (f32, f32, f32, f32) {
    match fit.ratio() {
        Some(r) if w / h > r => ((w - h * r) / 2.0, 0.0, h * r, h),
        Some(r) => (0.0, (h - w / r) / 2.0, w, w / r),
        None => (0.0, 0.0, w, h),
    }
}

/// A quiet link under the welcome screen's main button.
fn welcome_link(
    key: &'static str,
    label: &'static str,
    glyph: &'static Icon,
    press: fn(&mut State, &mut Tx),
) -> El {
    pressable(
        row()
            .key(key)
            .role("button")
            .label(label)
            .h(28.0)
            .px(8.0)
            .gap(6.0)
            .center()
            .radius(6.0)
            .continuous_corners()
            .hover_fill(ink(0.05))
            .hover_group()
            .on_press(press),
    )
    .child(
        icon(glyph, 14.0)
            .color(rgb(TEXT_FAINT))
            .group_color(rgb(TEXT))
            .a11y_hidden(),
    )
    .child(
        text(label)
            .font(DESCRIPTION)
            .color(rgb(TEXT_BODY))
            .a11y_hidden(),
    )
}

/// The Open link dialog: a field for the link, centered over a dimmed window.
fn link_dialog(s: &State, w: f32, h: f32) -> El {
    let resolving = s.link_job.is_some();
    let card_w = (w - 48.0).min(480.0);
    el().key("link-scrim")
        .absolute(0.0, 0.0)
        .size(w, h)
        .center()
        .fill(black(if theme::is_dark() { 0.5 } else { 0.25 }))
        .on_press(|s: &mut State| s.link_open = false)
        .child(
            card(
                col()
                    .key("link-dialog")
                    .on_escape(|s: &mut State, _: &mut Tx| s.link_open = false)
                    .role("dialog")
                    .label(t("Open a link"))
                    .w(card_w)
                    .px(20.0)
                    .pt(18.0)
                    .pb(16.0)
                    .gap(12.0)
                    .on_press(|_: &mut State| {}),
            )
            .fill(rgb(GLASS))
            .child(text(t("Open a link")).font(STRONG).color(rgb(TEXT)))
            .child(
                text(t("Paste a link from YouTube, TikTok, Instagram, X, Facebook, Reddit, Vimeo and most other sites, or to a video file or stream. Play it now, or download it to watch later."))
                    .font(DESCRIPTION)
                    .color(rgb(TEXT_BODY))
                    .wrap(),
            )
            .child(
                row()
                    .w_full()
                    .h(34.0)
                    .pl(10.0)
                    .gap(8.0)
                    .center_y()
                    .radius(8.0)
                    .continuous_corners()
                    .fill(ink(0.05))
                    .border_gradient(RIM, ink(0.14), ink(0.08))
                    .child(icon(&LINK, 14.0).color(rgb(TEXT_FAINT)).a11y_hidden())
                    .child(
                        text_input(&s.link_input, BODY)
                            .key("link-input")
                            .label(t("Link"))
                            .placeholder("https://", rgb(TEXT_FAINT))
                            .color(rgb(TEXT))
                            .grow(1.0)
                            .min_w(0.0)
                            .on_edit(|s: &mut State| &mut s.link_input)
                            .on_submit(|s: &mut State, _: &mut Tx| {
                                let text = s.link_input.text.clone();
                                s.open_link(&text);
                            }),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(ytdlp_status(s))
                    .child(el().grow(1.0))
                    .child(dialog_button("link-cancel", t("Cancel"), false, |s| s.link_open = false))
                    .child(dialog_button("link-download", t("Download"), false, |s| {
                        let text = s.link_input.text.clone();
                        s.download_link(&text);
                    }))
                    .child(dialog_button(
                        "link-open",
                        if resolving { t("Finding…") } else { t("Play") },
                        true,
                        |s| {
                            let text = s.link_input.text.clone();
                            s.open_link(&text);
                        },
                    )),
            ),
        )
}

/// A text button in a dialog; the primary one is filled.
fn dialog_button(
    key: &'static str,
    label: &'static str,
    primary: bool,
    press: fn(&mut State),
) -> El {
    let mut button = row()
        .key(key)
        .role("button")
        .label(label)
        .h(30.0)
        .px(14.0)
        .center()
        .radius(7.0)
        .continuous_corners()
        .on_press(move |s: &mut State| press(s));
    button = if primary {
        button
            .fill(rgb(PRIMARY))
            .hover_fill(rgb(PRIMARY_HOVER))
            .press_fill(rgb(PRIMARY_PRESS))
    } else {
        button.fill(ink(0.06)).hover_fill(ink(0.11))
    };
    pressable(button).child(
        text(label)
            .font(STRONG)
            .color(if primary {
                rgb(PRIMARY_INK)
            } else {
                rgb(TEXT_SOFT)
            })
            .a11y_hidden(),
    )
}

/// Whether yt-dlp, which sites like YouTube need, is ready, with a way to get it.
fn ytdlp_status(s: &State) -> El {
    let note = |t: &'static str| text(t).font(DESCRIPTION).color(rgb(TEXT_FAINT)).truncate();
    match (s.ytdlp_ready, s.ytdlp_job.is_some()) {
        (_, true) => note(t("Getting things ready…")),
        (Some(false), false) => row()
            .key("get-ytdlp")
            .role("button")
            .label(t("Get yt-dlp, which sites like YouTube need"))
            .gap(6.0)
            .center_y()
            .on_press(|s: &mut State| s.ytdlp_job(true))
            .child(icon(&DOWNLOAD, 14.0).color(rgb(AMBER)).a11y_hidden())
            .child(
                text(t("Get the download tools"))
                    .font(STRONG)
                    .color(rgb(AMBER))
                    .a11y_hidden(),
            ),
        _ => el(),
    }
}

/// Height of the app-drawn title bar; Windows' caption buttons sit at its right end.
pub(crate) const TITLE_H: f32 = 40.0;
/// The margin around the content panel below the title bar.
const GUTTER: f32 = 6.0;

/// The title bar, in the style of OpenCode's: navigation on the left, where you are as a
/// breadcrumb, actions on the right before the window's own buttons. It drags the window.
fn titlebar(s: &State, w: f32, trailing: f32) -> El {
    let here = if s.settings_open {
        t("Settings").to_owned()
    } else if s.library_visible() {
        t("Library").to_owned()
    } else if let Some(name) = &s.name {
        name.clone()
    } else {
        t("Start page").to_owned()
    };
    let at_home = s.player.is_none() && !s.settings_open && !s.library_visible();
    row()
        .key("titlebar")
        .w(w)
        .h(TITLE_H)
        .pl(8.0)
        .pr(trailing + 6.0)
        .gap(2.0)
        .center_y()
        .window_drag()
        .child(
            toggle_button("titlebar-home", t("Start page"), &HOME, at_home)
                .help_keys([t("Ctrl"), "H"])
                .on_press(|s: &mut State, tx: &mut Tx| s.go_home(tx)),
        )
        .child(
            toggle_button(
                "titlebar-library",
                t("Library"),
                &LIBRARY,
                s.library_visible(),
            )
            .help_keys([t("Ctrl"), "L"])
            .on_press(State::toggle_library),
        )
        .child(
            toggle_button("titlebar-queue", t("Play queue"), &QUEUE, s.show_queue)
                .help_keys(["Q"])
                .on_press(|s: &mut State| s.show_queue = !s.show_queue),
        )
        .child(el().w(1.0).h(16.0).mx(8.0).fill(ink(0.10)).a11y_hidden())
        .child(pressable(
            row()
                .key("titlebar-brand")
                .role("button")
                .label(t("Start page"))
                .h(28.0)
                .px(6.0)
                .center_y()
                .radius(6.0)
                .hover_fill(ink(0.06))
                .child(logo(
                    "titlebar-mark",
                    s.mark.as_ref(),
                    14.0,
                    rgb(TEXT_MUTED),
                ))
                .child(
                    text("voidreel")
                        .font(BODY)
                        .color(rgb(TEXT_FAINT))
                        .ml(7.0)
                        .a11y_hidden(),
                )
                .on_press(|s: &mut State, tx: &mut Tx| s.go_home(tx)),
        ))
        .child(
            text("/")
                .font(BODY)
                .color(rgb(TEXT_FAINT))
                .mr(7.0)
                .a11y_hidden(),
        )
        .child(
            text(here)
                .key("titlebar-here")
                .font(STRONG)
                .color(rgb(TEXT))
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(el().grow(1.0))
        .child(
            toggle_button(
                "titlebar-on-top",
                t("Always on top"),
                &PIN,
                s.on_top || s.mini.is_some(),
            )
            .help_keys([t("Ctrl"), "T"])
            .on_press(State::toggle_on_top),
        )
        .child(
            icon_button("titlebar-open", t("Open video"), &PLUS)
                .help_keys([t("Ctrl"), "O"])
                .on_press(choose),
        )
        .child(
            toggle_button("titlebar-settings", t("Settings"), &GEAR, s.settings_open)
                .help_keys([t("Ctrl"), ","])
                .on_press(|s: &mut State| {
                    if s.settings_open {
                        s.settings_open = false;
                    } else {
                        s.open_settings(s.settings_tab);
                    }
                }),
        )
}

pub(super) fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.keyboard_focus_only();
    let dark = s.mode.is_dark(cx.system_dark());
    theme::set(theme::find(&s.theme_id).palette(dark), dark);
    cx.caption_color(rgb(TEXT_MUTED));
    let (w, h) = cx.window_size();
    s.window_size.set((w, h));
    let full = cx.is_full_screen();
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
    let panel = |pw: f32, ph: f32| {
        if s.settings_open {
            settings_view::page(s, pw, ph, dark)
        } else {
            content(s, pw, ph, full)
        }
        .dir(dir)
    };
    let root = if full {
        panel(w, h)
    } else {
        let trailing = cx.chrome_insets().trailing;
        droppable(col().key("app"))
            .w_full()
            .h_full()
            .fill(rgb(PAGE))
            .child(titlebar(s, w, trailing))
            .child(
                panel(w - 2.0 * GUTTER, h - TITLE_H - GUTTER)
                    .absolute(GUTTER, TITLE_H)
                    .radius(10.0)
                    .continuous_corners()
                    .clip_rounded(10.0)
                    .border_gradient(RIM, ink(0.10), ink(0.05)),
            )
    };
    if s.link_open {
        root.child(link_dialog(s, w, h).dir(dir))
    } else {
        root
    }
}

/// Files dropped anywhere on `el` open; folders dropped on the library page are watched.
fn droppable(el: El) -> El {
    el.on_drop_files(|s: &mut State, paths, _| {
        s.dropping = false;
        if s.library_visible() && !paths.is_empty() && paths.iter().all(|p| p.is_dir()) {
            for folder in paths {
                s.add_folder(folder.clone());
            }
        } else {
            s.open_all(paths.to_vec());
        }
    })
    .on_drop_hover(|s: &mut State, over, _| s.dropping = over)
}

/// Everything below the title bar (the whole window in fullscreen), w by h points.
fn content(s: &State, w: f32, h: f32, full: bool) -> El {
    let mut root = col().key("window").size(w, h).fill(rgb(STAGE));
    if full {
        root = droppable(root);
    }
    let mut bottom = h;
    if s.library_visible() {
        root = root.child(library_view::page(s, w, h));
    } else if let Some(p) = &s.player
        && s.error().is_none()
    {
        let view = s.view;
        // A picture on its side is laid out in the window turned a quarter, then turned back.
        let (bw, bh) = if view.sideways() { (h, w) } else { (w, h) };
        let (_, _, vw, vh) = picture_rect(s.fit, bw, bh);
        let (x, y) = ((w - vw) / 2.0, (h - vh) / 2.0);
        let fit = match s.fit {
            Fit::Contain => SurfaceFit::Fit,
            Fit::Fill => SurfaceFit::Fill,
            _ => SurfaceFit::Stretch,
        };
        let shown = s.now < s.show_until
            || !p.is_playing()
            || s.scrub.is_some()
            || s.over_controls
            || s.controls_focused
            || s.menu.is_some();
        let pointer = if shown {
            Cursor::Default
        } else {
            Cursor::Hidden
        };
        let mut frame = el()
            .key("video")
            .cursor(pointer)
            .label(t("Toggle playback"))
            .absolute(x, y)
            .size(vw, vh)
            .video(p, fit)
            .on_pointer_move(|s: &mut State, _| s.show_controls())
            // Ctrl and the wheel zoom.
            .on_wheel(|s: &mut State, e, _| {
                if !e.mods.cmd || e.dy == 0.0 {
                    return false;
                }
                s.view.zoom_times((-e.dy * 0.002).clamp(-0.5, 0.5).exp());
                s.show_controls();
                true
            });
        if view.turns != 0 {
            frame = frame.rotate(view.radians());
        }
        if view.mirror || view.zoom != 1.0 {
            let sx = if view.mirror { -view.zoom } else { view.zoom };
            frame = frame.scale_xy(sx, view.zoom);
        }
        if view.pan != (0.0, 0.0) {
            frame = frame.offset(view.pan.0 * w, view.pan.1 * h);
        }
        frame = if view.zoom > 1.0 {
            // A zoomed picture drags around; a click without a drag still toggles playback.
            frame
                .cursor(if shown { Cursor::Grab } else { Cursor::Hidden })
                .on_drag(move |s: &mut State, d: &mut Drag, _| match d.phase {
                    Phase::Down => d.data_xy = [s.view.pan.0, s.view.pan.1],
                    Phase::Move => {
                        let [x0, y0] = d.data_xy;
                        s.view.pan_to(x0 + d.dx / w, y0 + d.dy / h);
                    }
                    Phase::Up => {
                        if d.cancelled() {
                            let [x0, y0] = d.data_xy;
                            s.view.pan_to(x0, y0);
                        } else if d.dx.hypot(d.dy) < 4.0 {
                            s.toggle();
                        }
                    }
                })
        } else {
            frame.on_press(State::toggle)
        };
        // Colour adjustments recolour what's behind a layer over the picture (element filters
        // don't reach a video surface).
        let grade = (!s.adjust.is_identity()).then(|| {
            let (gx, gy, gw, gh) = shown_picture(s, p, vw, vh, w, h, fit);
            el().key("grade")
                .absolute(gx, gy)
                .size(gw, gh)
                .a11y_hidden()
                .backdrop_blur(BackdropBlur::new(GRADE_SIGMA).color_matrix(s.adjust.matrix()))
        });
        // Clicks outside a forced-ratio picture still toggle playback.
        root = root
            .child(
                el().key("stage")
                    .absolute(0.0, 0.0)
                    .size(w, h)
                    .a11y_hidden()
                    .cursor(pointer)
                    // Leaving the window puts the controls away at once.
                    .on_hover_change(|s: &mut State, over, _| {
                        if !over && !s.over_controls {
                            s.show_until = s.now;
                        }
                    })
                    .on_press(State::toggle)
                    .on_pointer_move(|s: &mut State, _| s.show_controls()),
            )
            .child(
                // Keeps a zoomed or turned picture inside the window.
                el().key("picture-clip")
                    .absolute(0.0, 0.0)
                    .size(w, h)
                    .clip_rounded(0.0)
                    .child(frame)
                    .children(grade),
            );
        if p.state() == PlayerState::Loading {
            let turn = (s.now / 1.2).fract() as f32 * std::f32::consts::TAU;
            root = root.child(
                logo("loading", s.logo.as_ref(), 56.0, Color::WHITE.alpha(0.85))
                    .role("progressbar")
                    .label(t("Opening video"))
                    .absolute((w - 56.0) / 2.0, (h - 56.0) / 2.0)
                    .rotate(turn),
            );
        }
        let (_, bar_y, _, _) = transport_frame(w, h, full);
        if shown {
            bottom = bar_y;
        }
        if let Some(cue) = p.active_text_cue().filter(|c| !c.trim().is_empty()) {
            let foot = if shown { bar_y } else { h - h * 0.06 };
            root = root.child(caption(s, cue, w, h, foot));
        }
        if !shown && p.duration().is_some_and(|d| d.is_finite() && d > 0.0) {
            root = root.child(progress_line(p, w, h));
        }
        if shown {
            root = root.child(controls(s, p, w, h, full));
            let duration = p.duration().filter(|d| d.is_finite()).unwrap_or_default();
            let (bar_x, _, bar_w, _) = transport_frame(w, h, full);
            if s.menu.is_none()
                && let Some(f) = s.hover
                && let Some(tip) =
                    hover_preview(s, duration, bar_x + f * bar_w, timeline_top(bar_y, full), w)
            {
                root = root.child(tip);
            }
            if let Some(menu) = menu_panel(s, p, w, h, full) {
                root = root.child(menu);
            }
        }
        if s.show_info {
            root = root.child(info_panel(s, p));
        }
    } else {
        root = root.child(welcome(s, h));
    }
    if s.show_queue {
        root = root.child(queue_panel(s, w, bottom));
    }
    if !s.downloads.is_empty() {
        root = root.child(downloads_panel(s, w, bottom));
    }
    if let Some((message, _)) = &s.toast {
        root = root.child(
            row()
                .key("toast-row")
                .absolute(0.0, 16.0)
                .w(w)
                .justify_center()
                .child(toast(message, w)),
        );
    }
    if s.dropping {
        root = root.child(drop_overlay(s, w, h));
    }
    root
}
