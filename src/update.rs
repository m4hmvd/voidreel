//! Finding out whether a newer voidreel is out. It asks GitHub which release is the latest (one
//! HTTPS request, at most once a day, nothing about you is sent) and compares its version with
//! this one. Settings › About turns it off.

/// Where people get voidreel.
pub(crate) const RELEASES: &str = "https://github.com/m4hmvd/voidreel/releases/latest";

/// How often voidreel asks, in seconds.
pub(crate) const CHECK_EVERY: u64 = 24 * 60 * 60;

/// This build's version.
pub(crate) const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// The latest release's version ("0.1.1"), from where GitHub's latest-release page redirects
/// to (`…/releases/tag/v0.1.1`). Runs on the calling thread.
pub(crate) fn latest() -> Option<String> {
    let out = crate::download::quiet("curl.exe")
        .args([
            "--silent",
            "--proto",
            "=https",
            "--max-time",
            "20",
            "--output",
            "NUL",
            "--write-out",
            "%{redirect_url}",
        ])
        .arg(RELEASES)
        .output()
        .ok()?;
    version_from_url(&String::from_utf8_lossy(&out.stdout))
}

/// "0.1.1" from `…/releases/tag/v0.1.1`.
fn version_from_url(url: &str) -> Option<String> {
    let tag = url.trim().rsplit_once("/tag/")?.1;
    let v = tag.strip_prefix('v').unwrap_or(tag);
    parse(v).map(|_| v.to_owned())
}

/// A version's numbers: "0.10.2" is `[0, 10, 2]`. Anything after a `-` (a pre-release) or a
/// non-number makes it `None`, so only plain releases are offered.
fn parse(v: &str) -> Option<Vec<u64>> {
    v.split('.').map(|n| n.parse().ok()).collect()
}

/// Whether `latest` is newer than `current`.
pub(crate) fn is_newer(latest: &str, current: &str) -> bool {
    match (parse(latest), parse(current)) {
        (Some(mut a), Some(mut b)) => {
            let len = a.len().max(b.len());
            a.resize(len, 0);
            b.resize(len, 0);
            a > b
        }
        _ => false,
    }
}

/// Seconds since 1970, for remembering when voidreel last asked.
pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_by_number() {
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.99.99"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("0.2.0-beta", "0.1.0"));
        assert!(!is_newer("", "0.1.0"));
    }

    #[test]
    #[ignore = "asks GitHub for the latest voidreel release"]
    fn asks_github_for_the_latest_release() {
        let v = latest().expect("a published release");
        assert!(parse(&v).is_some(), "{v}");
    }

    #[test]
    fn reads_the_version_from_the_release_page_address() {
        let url = "https://github.com/m4hmvd/voidreel/releases/tag/v0.1.1\n";
        assert_eq!(version_from_url(url).as_deref(), Some("0.1.1"));
        assert_eq!(
            version_from_url("https://github.com/x/y/releases/tag/0.2.0").as_deref(),
            Some("0.2.0")
        );
        assert_eq!(version_from_url(""), None);
        assert_eq!(version_from_url("https://github.com/x/y/releases"), None);
        assert_eq!(
            version_from_url("https://github.com/x/y/releases/tag/nightly"),
            None
        );
    }
}
