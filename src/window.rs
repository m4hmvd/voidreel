//! Window behaviour Rune doesn't offer on Windows yet: keeping the window above others.
#![allow(unsafe_code)]

/// Keeps voidreel's window above every other window, or stops doing so.
#[cfg(windows)]
pub(crate) fn set_on_top(on: bool) -> bool {
    use rune_win32::Win32::Foundation::{HWND, LPARAM};
    use rune_win32::Win32::System::Threading::GetCurrentProcessId;
    use rune_win32::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST,
        IsWindowVisible, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };

    /// Collects this process's visible app windows (Rune's `RuneWindow` class; the process also
    /// has hidden helper windows that must be left alone).
    unsafe extern "system" fn each(hwnd: HWND, found: LPARAM) -> i32 {
        // SAFETY: `found` is the `Vec` passed to `EnumWindows` below, alive for the whole call.
        let found = unsafe { &mut *(found as *mut Vec<HWND>) };
        let mut pid = 0u32;
        // SAFETY: plain Win32 queries on a window handle Windows just gave us.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == GetCurrentProcessId() && IsWindowVisible(hwnd) != 0 {
                let mut class = [0u16; 32];
                let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
                if n > 0 && String::from_utf16_lossy(&class[..n as usize]) == "RuneWindow" {
                    found.push(hwnd);
                }
            }
        }
        1
    }

    let mut found: Vec<HWND> = Vec::new();
    // SAFETY: `each` only touches `found`, which outlives the call.
    unsafe { EnumWindows(Some(each), &mut found as *mut Vec<HWND> as LPARAM) };
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let mut done = false;
    for hwnd in found {
        // SAFETY: changes only the z-order of our own window.
        done |= unsafe {
            SetWindowPos(
                hwnd,
                after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        } != 0;
    }
    done
}

#[cfg(not(windows))]
pub(crate) fn set_on_top(_on: bool) -> bool {
    false
}
