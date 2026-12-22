//! The play queue: which file comes next under the repeat and shuffle settings.

use std::path::{Path, PathBuf};

pub(crate) const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "m2ts", "ts", "3gp",
];
pub(crate) const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "vtt", "ass", "ssa"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub(crate) fn next(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }

    pub(crate) fn code(self) -> u64 {
        self as u64
    }

    pub(crate) fn from_code(code: u64) -> Self {
        match code {
            1 => Repeat::All,
            2 => Repeat::One,
            _ => Repeat::Off,
        }
    }
}

fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

pub(crate) fn is_video(path: &Path) -> bool {
    has_extension(path, VIDEO_EXTENSIONS)
}

pub(crate) fn is_subtitle(path: &Path) -> bool {
    has_extension(path, SUBTITLE_EXTENSIONS)
}

/// Dropped or chosen paths as a queue: files as given, folders replaced by the videos directly
/// inside them in name order.
pub(crate) fn expand(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(path)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|p| p.is_file() && is_video(p))
                .collect();
            inside.sort_by_key(|p| p.to_string_lossy().to_lowercase());
            out.extend(inside);
        } else {
            out.push(path.clone());
        }
    }
    out
}

/// The index to play after `at` finishes, or `None` to stop. `roll` is any random number; it
/// only matters when shuffling.
pub(crate) fn after(
    len: usize,
    at: usize,
    repeat: Repeat,
    shuffle: bool,
    roll: u64,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match repeat {
        Repeat::One => Some(at.min(len - 1)),
        _ if shuffle && len > 1 => {
            // Any index but the current one.
            let pick = (roll % (len as u64 - 1)) as usize;
            Some(if pick >= at { pick + 1 } else { pick })
        }
        Repeat::All => Some((at + 1) % len),
        Repeat::Off => (at + 1 < len).then_some(at + 1),
    }
}

/// The index for an explicit "next" (`step` 1) or "previous" (`step` -1), wrapping around.
pub(crate) fn skip(len: usize, at: usize, step: isize) -> Option<usize> {
    (len > 1).then(|| (at as isize + step).rem_euclid(len as isize) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_modes_choose_the_next_file() {
        assert_eq!(after(3, 0, Repeat::Off, false, 0), Some(1));
        assert_eq!(after(3, 2, Repeat::Off, false, 0), None);
        assert_eq!(after(3, 2, Repeat::All, false, 0), Some(0));
        assert_eq!(after(3, 1, Repeat::One, false, 0), Some(1));
        assert_eq!(after(0, 0, Repeat::All, false, 0), None);
    }

    #[test]
    fn shuffle_never_repeats_the_current_file() {
        for roll in 0..20 {
            let next = after(4, 2, Repeat::Off, true, roll).unwrap();
            assert!(next < 4 && next != 2);
        }
        assert_eq!(after(1, 0, Repeat::Off, true, 7), None);
    }

    #[test]
    fn next_and_previous_wrap() {
        assert_eq!(skip(3, 2, 1), Some(0));
        assert_eq!(skip(3, 0, -1), Some(2));
        assert_eq!(skip(1, 0, 1), None);
    }

    #[test]
    fn recognises_media_by_extension() {
        assert!(is_video(Path::new("a/B.MKV")));
        assert!(!is_video(Path::new("a/b.srt")));
        assert!(is_subtitle(Path::new("b.SRT")));
        assert_eq!(Repeat::from_code(Repeat::One.code()), Repeat::One);
    }
}
