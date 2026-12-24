pub(crate) fn clock(seconds: f64) -> String {
    let seconds = if seconds.is_finite() {
        seconds as u64
    } else {
        0
    };
    let minutes = seconds / 60;
    if minutes >= 60 {
        format!("{}:{:02}:{:02}", minutes / 60, minutes % 60, seconds % 60)
    } else {
        format!("{}:{:02}", minutes, seconds % 60)
    }
}

pub(crate) fn target(seconds: f64, duration: f64) -> Option<f64> {
    (duration.is_finite() && duration > 0.0 && seconds.is_finite())
        .then(|| seconds.clamp(0.0, duration))
}

/// A typed time: "1:23", "1:02:03", "90" (seconds), "1.5" or "50%" (of `duration`). Clamped
/// to the video's length when that is known.
pub(crate) fn parse_time(text: &str, duration: f64) -> Option<f64> {
    let text = text.trim();
    let seconds = if let Some(share) = text.strip_suffix('%') {
        if duration <= 0.0 {
            return None;
        }
        share.trim().parse::<f64>().ok()? / 100.0 * duration
    } else {
        let parts: Vec<&str> = text.split(':').map(str::trim).collect();
        if parts.len() > 3 || parts.iter().any(|p| p.is_empty()) {
            return None;
        }
        let mut total = 0.0;
        for (i, part) in parts.iter().enumerate() {
            let last = i == parts.len() - 1;
            let value: f64 = part.parse().ok()?;
            // Minutes and seconds after a colon stay under 60; only the last part has decimals.
            if value < 0.0 || (i > 0 && value >= 60.0) || (!last && value.fract() != 0.0) {
                return None;
            }
            total = total * 60.0 + value;
        }
        total
    };
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    Some(if duration > 0.0 {
        seconds.min(duration)
    } else {
        seconds
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_times() {
        assert_eq!(parse_time("1:23", 0.0), Some(83.0));
        assert_eq!(parse_time(" 1:02:03 ", 0.0), Some(3723.0));
        assert_eq!(parse_time("90", 0.0), Some(90.0));
        assert_eq!(parse_time("1.5", 0.0), Some(1.5));
        assert_eq!(parse_time("50%", 200.0), Some(100.0));
        assert_eq!(parse_time("9:00", 120.0), Some(120.0));
        for bad in ["", "1:75", "a:10", "1::2", "-5", "1:2:3:4", "50%", "1.5:10"] {
            assert_eq!(parse_time(bad, 0.0), None, "{bad}");
        }
    }

    #[test]
    fn clock_displays_whole_seconds_and_hours() {
        assert_eq!(clock(65.9), "1:05");
        assert_eq!(clock(3661.0), "1:01:01");
        assert_eq!(clock(f64::NAN), "0:00");
    }

    #[test]
    fn skip_stops_at_either_end() {
        assert_eq!(target(-4.0, 10.0), Some(0.0));
        assert_eq!(target(14.0, 10.0), Some(10.0));
        assert_eq!(target(5.5, 10.0), Some(5.5));
    }

    #[test]
    fn unknown_duration_disables_seek() {
        for duration in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(target(5.0, duration), None);
        }
    }
}
