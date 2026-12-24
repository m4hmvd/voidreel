//! `.m3u` and `.m3u8` playlist files: reading them into the queue and saving the queue as one.
//!
//! A playlist *file* on disk is a list of videos. A playlist *link* ending in `.m3u8` is an HLS
//! stream instead, which plays as a link (see `links`); only local files come through here.

use crate::{links, queue};
use std::path::{Path, PathBuf};

pub(crate) const EXTENSIONS: &[&str] = &["m3u", "m3u8"];
/// Playlists bigger than this aren't lists of videos someone made.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 10_000;

/// Whether `path` is a playlist file (not a link to a stream).
pub(crate) fn is_playlist(path: &Path) -> bool {
    links::link_of(path).is_none()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// The videos a playlist file lists, in order.
pub(crate) fn read(path: &Path) -> Result<Vec<PathBuf>, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err("too big".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let base = path.parent().unwrap_or(Path::new(""));
    Ok(parse(&decode(&bytes), base, is_network(path)))
}

/// UTF-8 when it is (with or without a byte order mark), else the old Windows code page most
/// `.m3u` files from other players use, read as Latin-1.
fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

/// Whether a path is on another computer (`\\server\share\...`).
fn is_network(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s.starts_with(r"\\") || s.starts_with("//")
}

/// The entries of a playlist's text. Relative paths are taken from `base`, the playlist's own
/// folder. Paths on other computers are skipped unless the playlist itself is on one, so a
/// playlist from the internet can't make Windows sign in to a stranger's server.
pub(crate) fn parse(text: &str, base: &Path, from_network: bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if links::is_link(line) {
            out.push(PathBuf::from(line));
        } else {
            let entry = match line.strip_prefix("file:///") {
                Some(rest) => PathBuf::from(percent_decode(rest)),
                None if line.to_ascii_lowercase().contains("://") => continue,
                None => base.join(line),
            };
            if (is_network(&entry) && !from_network) || is_playlist(&entry) {
                continue;
            }
            if queue::is_video(&entry) && entry.is_file() {
                out.push(entry);
            }
        }
        if out.len() >= MAX_ENTRIES {
            break;
        }
    }
    out
}

/// `%20` and friends in a `file:///` address, back to the characters they stand for.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%'
            && let Some(hex) = text.get(at + 1..at + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The queue as an extended M3U playlist, in UTF-8. `title` names each entry.
pub(crate) fn write(entries: &[PathBuf], title: impl Fn(&Path) -> String) -> String {
    let mut out = String::from("#EXTM3U\n");
    for path in entries {
        let name = title(path).replace(['\r', '\n'], " ");
        let location = path.to_string_lossy().replace(['\r', '\n'], "");
        out.push_str(&format!("#EXTINF:-1,{name}\n{location}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
    }

    #[test]
    fn local_playlist_files_but_not_stream_links() {
        assert!(is_playlist(Path::new(r"C:\Videos\list.M3U")));
        assert!(is_playlist(Path::new("list.m3u8")));
        assert!(!is_playlist(Path::new(
            "https://example.com/live/index.m3u8"
        )));
        assert!(!is_playlist(Path::new("clip.mp4")));
    }

    #[test]
    fn reads_relative_absolute_file_and_link_entries() {
        let dir = fixtures();
        let clip = dir.join("test-pattern.mp4");
        let text = format!(
            "#EXTM3U\n#EXTINF:5,Pattern\ntest-pattern.mp4\n\n{}\nfile:///{}\nhttps://example.com/a.mp4\nmissing.mp4\nnotes.txt\nother.m3u\nftp://example.com/b.mp4\n",
            clip.display(),
            clip.display()
                .to_string()
                .replace('\\', "/")
                .replace(' ', "%20"),
        );
        let got = parse(&text, &dir, false);
        assert_eq!(
            got,
            vec![
                clip.clone(),
                clip.clone(),
                clip,
                PathBuf::from("https://example.com/a.mp4")
            ]
        );
    }

    #[test]
    fn skips_other_computers_unless_the_list_is_on_one() {
        let text = r"\\server\share\film.mp4";
        assert!(parse(text, Path::new(r"C:\Videos"), false).is_empty());
    }

    #[test]
    fn decodes_utf8_with_a_mark_and_old_code_pages() {
        assert_eq!(decode(b"\xEF\xBB\xBFcaf\xC3\xA9"), "café");
        assert_eq!(decode(b"caf\xE9"), "café");
    }

    #[test]
    fn written_playlists_read_back() {
        let clip = fixtures().join("test-pattern.mp4");
        let link = PathBuf::from("https://example.com/a.mp4");
        let text = write(&[clip.clone(), link.clone()], |p| {
            format!("{}\nsneaky", p.display())
        });
        assert!(text.starts_with("#EXTM3U\n#EXTINF:-1,"));
        assert_eq!(text.lines().count(), 5);
        assert_eq!(parse(&text, Path::new(""), false), vec![clip, link]);
    }
}
