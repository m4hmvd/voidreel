//! Video links: direct links to a video file or stream play as they are; links to a page (YouTube
//! and the many other sites yt-dlp knows) are turned into a playable address by yt-dlp, if it is
//! installed. A link travels through the queue and the recent list as a `PathBuf` holding the
//! address, which no Windows file path can be mistaken for, since a path can't contain "://".

use crate::i18n::t;
use std::path::Path;

/// The address `path` holds, if it is a link rather than a file.
pub(crate) fn link_of(path: &Path) -> Option<String> {
    let s = path.to_str()?;
    is_link(s).then(|| s.to_owned())
}

/// Whether `text` is a link voidreel can try to play.
pub(crate) fn is_link(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    ["http://", "https://", "rtsp://", "rtmp://", "mms://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme) && lower.len() > scheme.len())
}

/// Whether a link points straight at a video file or stream, which needs no yt-dlp.
pub(crate) fn is_direct(link: &str) -> bool {
    let lower = link.trim().to_ascii_lowercase();
    if !lower.starts_with("http") {
        return true;
    }
    let path = lower.split(['?', '#']).next().unwrap_or("");
    [
        ".mp4", ".m4v", ".mov", ".webm", ".mkv", ".avi", ".wmv", ".ts", ".m3u8", ".mpd", ".mp3",
        ".m4a",
    ]
    .iter()
    .any(|ext| path.ends_with(ext))
}

/// A readable name for a link: its last path segment, or its host.
pub(crate) fn title_of(link: &str) -> String {
    let rest = link.split("://").nth(1).unwrap_or(link);
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    let mut parts = path.split('/').filter(|p| !p.is_empty());
    let host = parts.next().unwrap_or(rest).to_owned();
    let last = parts.next_back().map(percent_decode);
    match last {
        Some(name) if !name.is_empty() => name,
        _ => host,
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            out.push(b);
            i += 3;
        } else {
            out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A link resolved to something the player can open, and its title.
pub(crate) struct Resolved {
    pub link: String,
    pub direct: String,
    pub title: String,
}

/// Asks yt-dlp for a single progressive file (video and sound together, over http) for a page
/// link. Runs yt-dlp directly, never through a shell, with the link after `--`.
/// What `resolve` says when the site sends picture and sound only as separate streams, which
/// voidreel can't stream: it then saves the video first and plays it from disk.
pub(crate) const SEPARATE_STREAMS: &str = "separate-streams";

pub(crate) fn resolve(link: &str) -> Result<Resolved, String> {
    let mut cmd = crate::download::quiet(crate::download::ytdlp());
    cmd.args([
        "--no-playlist",
        "--no-warnings",
        "--quiet",
        "-f",
        "best[protocol^=http][vcodec!=none][acodec!=none][ext=mp4]/best[protocol^=http][vcodec!=none][acodec!=none]",
        "--print",
        "title",
        "--print",
        "urls",
        "--",
        link,
    ]);
    let out = cmd.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            t("Sites like YouTube need yt-dlp. Use Get the download tools in the link window (Ctrl+U).")
                .to_owned()
        } else {
            format!("Couldn't run yt-dlp: {e}")
        }
    })?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut lines = stdout.lines().map(str::trim).filter(|l| !l.is_empty());
    match (out.status.success(), lines.next(), lines.next()) {
        (true, Some(title), Some(direct)) if is_link(direct) => Ok(Resolved {
            link: link.to_owned(),
            direct: direct.to_owned(),
            title: title.to_owned(),
        }),
        _ => {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err
                .lines()
                .map(str::trim)
                .rfind(|l| !l.is_empty())
                .unwrap_or("");
            let line = line.trim_start_matches("ERROR:").trim();
            Err(if line.contains("Requested format is not available") {
                SEPARATE_STREAMS.to_owned()
            } else if line.is_empty() {
                t("That link has no video voidreel can play.").to_owned()
            } else {
                line.chars().take(160).collect()
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn tells_links_from_files() {
        assert!(is_link("https://example.com/a.mp4"));
        assert!(is_link("  HTTP://x.y "));
        assert!(!is_link("C:\\Videos\\a.mp4"));
        assert!(!is_link("https://"));
        assert_eq!(
            link_of(&PathBuf::from("https://a.b/c")),
            Some("https://a.b/c".into())
        );
        assert_eq!(link_of(&PathBuf::from("C:\\a.mp4")), None);
    }

    #[test]
    fn knows_direct_links() {
        assert!(is_direct("https://cdn.example.com/films/a.MP4?token=1"));
        assert!(is_direct("https://example.com/live/index.m3u8"));
        assert!(is_direct("rtsp://camera.local/stream"));
        assert!(!is_direct("https://www.youtube.com/watch?v=abc"));
    }

    #[test]
    fn names_links() {
        assert_eq!(
            title_of("https://cdn.example.com/films/My%20Film.mp4?x=1"),
            "My Film.mp4"
        );
        assert_eq!(title_of("https://www.youtube.com/"), "www.youtube.com");
        assert_eq!(title_of("https://example.com"), "example.com");
    }
}
