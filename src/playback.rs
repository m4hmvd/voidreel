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

#[cfg(test)]
mod tests {
    use super::*;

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
