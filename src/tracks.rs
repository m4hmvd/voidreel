//! A video's audio tracks: how each is named in the menu, and which one plays by default.

use crate::i18n::tf;
use rune::media::video::AudioTrack;

/// The most the sound delay moves the sound either way, in seconds, and one step of it.
pub(crate) const MAX_DELAY: f64 = rune::media::video::MAX_AUDIO_DELAY;
pub(crate) const DELAY_STEP: f64 = 0.05;

/// Languages in their own words, so the menu needs no translation: the tag's first part
/// (ISO 639-1 or 639-2).
const LANGUAGES: &[(&[&str], &str)] = &[
    (&["en", "eng"], "English"),
    (&["ja", "jpn"], "日本語"),
    (&["es", "spa"], "Español"),
    (&["fr", "fra", "fre"], "Français"),
    (&["de", "deu", "ger"], "Deutsch"),
    (&["it", "ita"], "Italiano"),
    (&["pt", "por"], "Português"),
    (&["ru", "rus"], "Русский"),
    (&["zh", "zho", "chi"], "中文"),
    (&["ko", "kor"], "한국어"),
    (&["ar", "ara"], "العربية"),
    (&["tr", "tur"], "Türkçe"),
    (&["hi", "hin"], "हिन्दी"),
    (&["pl", "pol"], "Polski"),
    (&["nl", "nld", "dut"], "Nederlands"),
    (&["sv", "swe"], "Svenska"),
    (&["uk", "ukr"], "Українська"),
    (&["fa", "fas", "per"], "فارسی"),
    (&["he", "heb"], "עברית"),
    (&["id", "ind"], "Bahasa Indonesia"),
    (&["th", "tha"], "ไทย"),
    (&["vi", "vie"], "Tiếng Việt"),
];

/// The tag's language, the same for "ja", "jpn" and "ja-JP": what voidreel remembers.
pub(crate) fn language(track: &AudioTrack) -> Option<String> {
    let tag = track.language.as_deref()?.trim();
    let first = tag.split(['-', '_']).next()?.to_lowercase();
    if first.is_empty() || first == "und" || first == "mul" || first == "zxx" {
        return None;
    }
    Some(
        LANGUAGES
            .iter()
            .find(|(codes, _)| codes.contains(&first.as_str()))
            .map_or(first, |(codes, _)| codes[0].to_owned()),
    )
}

/// What the menu calls the `at`-th track: its language, its name, and 5.1 or 7.1 for surround.
pub(crate) fn label(at: usize, track: &AudioTrack) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(code) = language(track) {
        let shown = LANGUAGES
            .iter()
            .find(|(codes, _)| codes[0] == code)
            .map_or_else(|| code.to_uppercase(), |(_, name)| (*name).to_owned());
        parts.push(shown);
    }
    if let Some(name) = &track.name
        && !parts.iter().any(|p| p.eq_ignore_ascii_case(name))
    {
        parts.push(name.clone());
    }
    match track.channels {
        Some(6) => parts.push("5.1".into()),
        Some(8) => parts.push("7.1".into()),
        _ => {}
    }
    if parts.is_empty() {
        return tf("Track {n}", &[("n", &(at + 1))]);
    }
    parts.join(" · ")
}

/// The track to play: the first in the remembered language, else the first.
pub(crate) fn preferred(tracks: &[AudioTrack], language_wanted: Option<&str>) -> usize {
    language_wanted
        .and_then(|want| {
            tracks
                .iter()
                .position(|t| language(t).as_deref() == Some(want))
        })
        .unwrap_or(0)
}

/// The delay after a step, rounded to whole steps and clamped.
pub(crate) fn step_delay(delay: f64, steps: i32) -> f64 {
    let raw = delay + f64::from(steps) * DELAY_STEP;
    (((raw / DELAY_STEP).round() * DELAY_STEP * 1000.0).round() / 1000.0)
        .clamp(-MAX_DELAY, MAX_DELAY)
}

/// "+150 ms", "−1.20 s".
pub(crate) fn delay_label(delay: f64) -> String {
    let ms = (delay * 1000.0).round() as i64;
    let sign = if ms > 0 {
        "+"
    } else if ms < 0 {
        "−"
    } else {
        ""
    };
    if ms.abs() < 1000 {
        format!("{sign}{} ms", ms.abs())
    } else {
        format!("{sign}{:.2} s", ms.abs() as f64 / 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(language: Option<&str>, name: Option<&str>, channels: u16) -> AudioTrack {
        AudioTrack {
            language: language.map(Into::into),
            name: name.map(Into::into),
            channels: Some(channels),
        }
    }

    #[test]
    fn tracks_are_named_in_their_own_language() {
        assert_eq!(label(0, &track(Some("ja"), None, 2)), "日本語");
        assert_eq!(label(0, &track(Some("jpn"), None, 6)), "日本語 · 5.1");
        assert_eq!(
            label(1, &track(Some("en-US"), Some("Commentary"), 2)),
            "English · Commentary"
        );
        assert_eq!(label(0, &track(Some("xho"), None, 2)), "XHO");
        assert_eq!(label(2, &track(Some("und"), None, 2)), "Track 3");
        assert_eq!(label(0, &track(None, Some("English"), 2)), "English");
    }

    #[test]
    fn the_remembered_language_plays_first() {
        let tracks = [
            track(Some("en"), None, 2),
            track(Some("jpn"), None, 2),
            track(Some("ja"), Some("Commentary"), 2),
        ];
        assert_eq!(preferred(&tracks, Some("ja")), 1);
        assert_eq!(preferred(&tracks, Some("fr")), 0);
        assert_eq!(preferred(&tracks, None), 0);
        assert_eq!(language(&tracks[1]).as_deref(), Some("ja"));
    }

    #[test]
    fn delay_steps_and_labels() {
        assert_eq!(step_delay(0.0, 3), 0.15);
        assert_eq!(step_delay(0.15, -4), -0.05);
        assert_eq!(step_delay(1.98, 5), MAX_DELAY);
        assert_eq!(delay_label(0.15), "+150 ms");
        assert_eq!(delay_label(-1.2), "−1.20 s");
        assert_eq!(delay_label(0.0), "0 ms");
    }
}
