//! Listing voidreel in Windows' Settings › Apps › Default apps, so it can be made the player for
//! every video type in one place. Windows lists an app there when `RegisteredApplications`
//! points at its `Capabilities` key, which names the ProgIDs the installer registers
//! (`voidreel.mp4`, …). Windows doesn't let an app make itself the default; people choose it on
//! that page, which [`open_settings`] opens.

use rune_core::win_reg::CURRENT_USER;
use std::path::Path;

/// voidreel's name in `RegisteredApplications`, and on the Default apps page.
const NAME: &str = "voidreel";
const APP_KEY: &str = r"Software\voidreel";
const CAPABILITIES: &str = r"Software\voidreel\Capabilities";
const REGISTERED: &str = r"Software\RegisteredApplications";

/// `key` under `base` (empty for the real `HKCU` layout; tests use a scratch key).
fn under(base: &str, key: &str) -> String {
    if base.is_empty() {
        key.to_owned()
    } else {
        format!(r"{base}\{key}")
    }
}

/// Lists voidreel, installed as `exe`, for the given extensions (`"mp4"`, …) with the ProgIDs
/// `voidreel.<ext>`.
pub(crate) fn register(exe: &Path, exts: &[&str]) -> Result<(), String> {
    register_under("", exe, exts)?;
    rune_update::win_install::folders::associations_changed();
    Ok(())
}

fn register_under(base: &str, exe: &Path, exts: &[&str]) -> Result<(), String> {
    let err = |e| format!("Couldn't register voidreel with Windows: {e:?}");
    let caps = CURRENT_USER
        .create_write(&under(base, CAPABILITIES))
        .map_err(err)?;
    caps.set_string("ApplicationName", NAME).map_err(err)?;
    caps.set_string(
        "ApplicationDescription",
        "A small, fast video player for Windows.",
    )
    .map_err(err)?;
    caps.set_string("ApplicationIcon", &format!("\"{}\",0", exe.display()))
        .map_err(err)?;
    let assoc = CURRENT_USER
        .create_write(&under(base, &format!(r"{CAPABILITIES}\FileAssociations")))
        .map_err(err)?;
    for ext in exts {
        assoc
            .set_string(&format!(".{ext}"), &format!("voidreel.{ext}"))
            .map_err(err)?;
    }
    CURRENT_USER
        .create_write(&under(base, REGISTERED))
        .map_err(err)?
        .set_string(NAME, &under(base, CAPABILITIES))
        .map_err(err)
}

/// Whether voidreel is listed on the Default apps page.
pub(crate) fn registered() -> bool {
    registered_under("")
}

fn registered_under(base: &str) -> bool {
    CURRENT_USER
        .open_read(&under(base, REGISTERED))
        .and_then(|k| k.get_string(NAME))
        .is_ok()
}

/// Whether the installer registered voidreel's ProgID for `ext` (`voidreel.mp4`, …).
pub(crate) fn opens(ext: &str) -> bool {
    CURRENT_USER
        .open_read(&format!(
            r"Software\Classes\voidreel.{ext}\shell\open\command"
        ))
        .is_ok()
}

/// Takes voidreel off the Default apps page, unless the listing belongs to an install outside
/// `root` (when given).
pub(crate) fn unregister(root: Option<&Path>) {
    if unregister_under("", root) {
        rune_update::win_install::folders::associations_changed();
    }
}

fn unregister_under(base: &str, root: Option<&Path>) -> bool {
    let caps = under(base, CAPABILITIES);
    if let Some(root) = root {
        let icon = CURRENT_USER
            .open_read(&caps)
            .and_then(|k| k.get_string("ApplicationIcon"))
            .unwrap_or_default()
            .to_lowercase();
        let root = root.display().to_string().to_lowercase();
        if !icon.is_empty() && !icon.contains(root.trim_end_matches('\\')) {
            return false;
        }
    }
    let _ = CURRENT_USER
        .open_write(&under(base, REGISTERED))
        .and_then(|k| k.delete_value(NAME));
    let _ = CURRENT_USER.delete_tree(&caps);
    let app = under(base, APP_KEY);
    if CURRENT_USER
        .open_read(&app)
        .and_then(|k| k.is_empty())
        .unwrap_or(false)
    {
        let _ = CURRENT_USER.delete_tree(&app);
    }
    true
}

/// Opens the Default apps page at voidreel's entry (Windows 11), or the page itself.
pub(crate) fn open_settings() {
    let page = if registered() {
        "ms-settings:defaultapps?registeredAppUser=voidreel"
    } else {
        "ms-settings:defaultapps"
    };
    let _ = crate::download::quiet("cmd")
        .args(["/c", "start", "", page])
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_unlists_voidreel_for_default_apps() {
        let base = format!(r"Software\voidreel-test-{}", std::process::id());
        let exe = Path::new(r"C:\Apps\voidreel\voidreel.exe");
        register_under(&base, exe, &["mp4", "mkv"]).unwrap();
        assert!(registered_under(&base));
        let assoc = CURRENT_USER
            .open_read(&under(&base, &format!(r"{CAPABILITIES}\FileAssociations")))
            .unwrap();
        assert_eq!(assoc.get_string(".mkv").unwrap(), "voidreel.mkv");
        let caps = CURRENT_USER.open_read(&under(&base, CAPABILITIES)).unwrap();
        assert_eq!(
            caps.get_string("ApplicationIcon").unwrap(),
            r#""C:\Apps\voidreel\voidreel.exe",0"#
        );
        drop((assoc, caps));
        // Another install's listing stays; this one's goes.
        assert!(!unregister_under(&base, Some(Path::new(r"D:\Other"))));
        assert!(registered_under(&base));
        assert!(unregister_under(
            &base,
            Some(Path::new(r"C:\Apps\voidreel\"))
        ));
        assert!(!registered_under(&base));
        assert!(CURRENT_USER.open_read(&under(&base, APP_KEY)).is_err());
        let _ = CURRENT_USER.delete_tree(&base);
    }
}
