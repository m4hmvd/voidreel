//! Subtitle files: SubRip (.srt), WebVTT (.vtt) and the dialogue lines of SubStation (.ass/.ssa),
//! read into plain cues and written back out as WebVTT for Rune's player, shifted by a delay.

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Every cue in `source`, in file order. Lines that don't parse are skipped.
pub(crate) fn parse(source: &str) -> Vec<Cue> {
    let source = source.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    if source.contains("[Events]") || source.lines().any(|l| l.starts_with("Dialogue:")) {
        return parse_ass(&source);
    }
    let mut cues = Vec::new();
    for block in source.split("\n\n") {
        let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
        let Some(timing) = lines.next() else { continue };
        let mut parts = timing.split("-->");
        let (Some(start), Some(end)) = (
            parts.next().and_then(stamp),
            parts
                .next()
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(stamp),
        ) else {
            continue;
        };
        let text = lines.map(clean).collect::<Vec<_>>().join("\n");
        if end > start && !text.trim().is_empty() {
            cues.push(Cue { start, end, text });
        }
    }
    cues
}

fn parse_ass(source: &str) -> Vec<Cue> {
    source
        .lines()
        .filter_map(|line| line.strip_prefix("Dialogue:"))
        .filter_map(|rest| {
            // Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text.
            let fields: Vec<&str> = rest.splitn(10, ',').collect();
            let (start, end) = (stamp(fields.get(1)?)?, stamp(fields.get(2)?)?);
            let text = clean(&fields.get(9)?.replace("\\N", "\n").replace("\\n", "\n"));
            (end > start && !text.trim().is_empty()).then_some(Cue { start, end, text })
        })
        .collect()
}

/// Drops markup (`<i>`, `{\an8}`) the overlay draws as plain text.
fn clean(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth = None;
    for c in line.chars() {
        match (depth, c) {
            (None, '<') => depth = Some('>'),
            (None, '{') => depth = Some('}'),
            (Some(close), c) if c == close => depth = None,
            (Some(_), _) => {}
            (None, c) => out.push(c),
        }
    }
    out.trim().to_owned()
}

/// `01:02:03,456`, `01:02:03.456`, `02:03.456` or SubStation's `1:02:03.45`, in seconds.
fn stamp(raw: &str) -> Option<f64> {
    let raw = raw.trim().replace(',', ".");
    let mut total = 0.0;
    let parts: Vec<&str> = raw.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    for part in &parts {
        let value: f64 = part.parse().ok()?;
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        total = total * 60.0 + value;
    }
    Some(total)
}

fn vtt_time(seconds: f64) -> String {
    let ms = (seconds.max(0.0) * 1000.0).round() as u64;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// The cues as a WebVTT document, each moved later by `delay` seconds (earlier when negative).
/// Cues pushed entirely before zero are dropped.
pub(crate) fn to_vtt(cues: &[Cue], delay: f64) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for cue in cues {
        let (start, end) = (cue.start + delay, cue.end + delay);
        if end <= 0.0 {
            continue;
        }
        let text = cue.text.replace("-->", "->");
        out.push_str(&format!(
            "{} --> {}\n{}\n\n",
            vtt_time(start),
            vtt_time(end),
            text
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_srt_with_markup_and_windows_line_ends() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Hello</i>\r\nthere\r\n\r\n2\r\n00:01:00,000 --> 00:01:02,250\r\n{\\an8}Top\r\n";
        let cues = parse(srt);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].start, 1.5);
        assert_eq!(cues[0].text, "Hello\nthere");
        assert_eq!(cues[1].end, 62.25);
        assert_eq!(cues[1].text, "Top");
    }

    #[test]
    fn reads_vtt_with_settings_and_short_stamps() {
        let vtt = "WEBVTT\n\nNOTE skip me\n\nintro\n00:05.000 --> 00:06.000 line:90%\nHi\n";
        assert_eq!(
            parse(vtt),
            vec![Cue {
                start: 5.0,
                end: 6.0,
                text: "Hi".into()
            }]
        );
    }

    #[test]
    fn reads_ass_dialogue() {
        let ass = "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:02.50,0:00:04.00,Default,,0,0,0,,{\\b1}One, two\\Nthree\n";
        let cues = parse(ass);
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].start, 2.5);
        assert_eq!(cues[0].text, "One, two\nthree");
    }

    #[test]
    fn writes_shifted_vtt_and_drops_cues_before_zero() {
        let cues = vec![
            Cue {
                start: 0.2,
                end: 0.4,
                text: "gone".into(),
            },
            Cue {
                start: 3661.0,
                end: 3662.5,
                text: "kept".into(),
            },
        ];
        let vtt = to_vtt(&cues, -0.5);
        assert!(vtt.starts_with("WEBVTT\n\n"));
        assert!(!vtt.contains("gone"));
        assert!(vtt.contains("01:01:00.500 --> 01:01:02.000\nkept"));
        assert_eq!(parse(&vtt)[0].start, 3660.5);
    }

    #[test]
    fn rejects_bad_stamps() {
        assert_eq!(stamp("nope"), None);
        assert_eq!(stamp("1:2:3:4"), None);
        assert_eq!(stamp("-1:00"), None);
        assert_eq!(stamp("00:00:01,000"), Some(1.0));
    }
}
