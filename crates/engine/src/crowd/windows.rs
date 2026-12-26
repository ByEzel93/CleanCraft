//! The open apps, as Windows knows them: programs with a window of their own in the taskbar.
use super::OpenApp;
use crate::sys::{self, wide};
use std::path::Path;
use std::ptr::null;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Shell::{SHOP_FILEPATH, SHObjectProperties};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
    WS_EX_TOOLWINDOW,
};
use windows_sys::core::BOOL;

fn owner(window: HWND) -> u32 {
    let mut process = 0;
    // SAFETY: `process` is writable, and Windows only looks at a window that is still there.
    unsafe { GetWindowThreadProcessId(window, &raw mut process) };
    process
}

/// The windows somebody can switch to, and the process of each.
fn windows() -> Vec<(HWND, u32)> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: Windows hands on the address it was given below, whose list lives during the call and is used by
        // nobody else. The others only ask about the window.
        unsafe {
            let is_tool = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            if IsWindowVisible(window) != 0 && !is_tool && GetWindow(window, GW_OWNER).is_null() {
                (*(list as *mut Vec<(HWND, u32)>)).push((window, owner(window)));
            }
        }
        1
    }
    let mut found: Vec<(HWND, u32)> = Vec::new();
    // SAFETY: `add` gets the address of `found`, which outlives the call.
    unsafe { EnumWindows(Some(add), (&raw mut found) as LPARAM) };
    found
}

pub(super) fn running() -> Vec<(bool, OpenApp)> {
    let mut all: Vec<u32> = windows().into_iter().map(|w| w.1).filter(|p| *p != std::process::id()).collect();
    all.sort_unstable();
    all.dedup();
    let app = |process: u32| {
        let path = sys::program_of(process)?;
        let name = path.file_stem()?.to_str()?.to_owned();
        // It draws the desktop and always runs.
        (!name.eq_ignore_ascii_case("explorer")).then(|| (true, OpenApp { process: process.cast_signed(), id: name.to_lowercase(), name, path }))
    };
    all.into_iter().filter_map(app).collect()
}

/// Closes its windows, as their button does. The program may ask first.
pub(super) fn quit(process: i32) -> bool {
    let own = windows().into_iter().filter(|w| w.1 == process.cast_unsigned());
    // SAFETY: plain values; a window that is gone meanwhile is answered with 0.
    own.map(|(window, _)| unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } != 0).fold(false, |any, asked| any | asked)
}

pub(super) fn is_open(process: i32) -> bool {
    sys::program_of(process.cast_unsigned()).is_some()
}

/// The process of the app somebody works with right now.
pub(crate) fn front() -> Option<i32> {
    // SAFETY: takes nothing.
    let window = unsafe { GetForegroundWindow() };
    (!window.is_null()).then(|| owner(window).cast_signed())
}

/// Whether a program at this place, or in this folder, runs.
pub(crate) fn is_open_at(app: &Path) -> bool {
    sys::processes().into_iter().any(|(process, _)| sys::program_of(process).is_some_and(|p| p.starts_with(app)))
}

/// Opens the window with the properties of a file.
pub(crate) fn show_info(path: &Path) {
    let path = wide(path);
    // SAFETY: `path` ends in zero and outlives the call; no window and no page are allowed.
    unsafe { SHObjectProperties(std::ptr::null_mut(), SHOP_FILEPATH.cast_unsigned(), path.as_ptr(), null()) };
}
