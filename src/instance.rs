use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::Path,
    ptr::null,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM},
    System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetPropW, GetWindowLongW, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic,
        IsWindowVisible, SW_RESTORE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SetForegroundWindow, SetPropW, SetWindowPos, ShowWindowAsync, WS_EX_TOPMOST,
    },
};

// WebView2 is a native child. Hiding a focused trailer does not guarantee that
// the parent gets keyboard focus back. Never activate a background application.
pub fn focus_editor(frame: &eframe::Frame) {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{GetFocus, SetFocus},
        WindowsAndMessaging::{GetForegroundWindow, IsChild},
    };
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let parent = win.hwnd.get() as HWND;
    unsafe {
        if GetForegroundWindow() != parent {
            return;
        }
        let focus = GetFocus();
        if focus.is_null() || IsChild(parent, focus) != 0 {
            SetFocus(parent);
        }
    }
}

pub struct Instance {
    _lock: OwnedHandle,
    pub tag: Vec<u16>,
}

fn tag(path: &Path) -> Vec<u16> {
    let mut hash = DefaultHasher::new();
    path.as_os_str().to_ascii_lowercase().hash(&mut hash);
    format!(r"Local\Cielata-{:016x}", hash.finish())
        .encode_utf16()
        .chain([0])
        .collect()
}

fn claim(tag: &[u16]) -> io::Result<Option<OwnedHandle>> {
    unsafe {
        let handle = CreateMutexW(null(), 0, tag.as_ptr());
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Don't keep the first instance's mutex alive while waiting for its window.
            CloseHandle(handle);
            return Ok(None);
        }
        Ok(Some(OwnedHandle::from_raw_handle(handle)))
    }
}

pub fn register(cc: &eframe::CreationContext<'_>, tag: &[u16]) -> io::Result<()> {
    let RawWindowHandle::Win32(window) = cc.window_handle().map_err(io::Error::other)?.as_raw()
    else {
        return Err(io::Error::other("Missing Windows handle"));
    };
    let hwnd = window.hwnd.get() as HWND;
    if unsafe { SetPropW(hwnd, tag.as_ptr(), hwnd) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

struct Search<'a> {
    tag: &'a [u16],
    window: HWND,
}

unsafe extern "system" fn find(hwnd: HWND, data: LPARAM) -> i32 {
    // EnumWindows calls synchronously, with the Search borrowed by acquire.
    unsafe {
        let search = &mut *(data as *mut Search<'_>);
        if IsWindowVisible(hwnd) != 0 && GetPropW(hwnd, search.tag.as_ptr()) == hwnd {
            search.window = hwnd;
            return 0;
        }
    }
    1
}

pub fn acquire(path: &Path) -> io::Result<Option<Instance>> {
    let tag = tag(path);
    // A second launch can race both startup and shutdown.
    for _ in 0..100 {
        if let Some(lock) = claim(&tag)? {
            return Ok(Some(Instance { _lock: lock, tag }));
        }
        let mut search = Search {
            tag: &tag,
            window: std::ptr::null_mut(),
        };
        unsafe {
            EnumWindows(Some(find), (&mut search as *mut Search<'_>) as LPARAM);
            let hwnd = search.window;
            if !hwnd.is_null() {
                if IsIconic(hwnd) != 0 {
                    ShowWindowAsync(hwnd, SW_RESTORE);
                    for _ in 0..50 {
                        if IsIconic(hwnd) == 0 {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                if SetForegroundWindow(hwnd) == 0 {
                    // Windows may restrict focus changes from background launchers.
                    let pinned = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
                    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE;
                    SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
                    if !pinned {
                        SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
                    }
                }
                return Ok(None);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(None)
}

#[test]
fn lock_is_per_installation_and_released_on_exit() {
    let root = tempfile::tempdir().unwrap();
    let a = tag(&root.path().join("First"));
    let b = tag(&root.path().join("Second"));
    let first = claim(&a).unwrap().unwrap();
    assert!(claim(&a).unwrap().is_none());
    assert!(claim(&b).unwrap().is_some());
    drop(first);
    assert!(claim(&a).unwrap().is_some());
}

use crate::controls::Theme;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, ICON_BIG, SendMessageW, WM_SETICON,
};
#[derive(Default)]
pub struct Taskbar {
    current: Option<(isize, Theme)>,
    owned: Option<OwnedIcon>,
}
struct OwnedIcon(isize);
impl Drop for OwnedIcon {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.0 as _);
        }
    }
}
fn large_icon(theme: Theme) -> Option<OwnedIcon> {
    use image::ImageEncoder;
    let data =
        crate::design::themed_icon((theme != Theme::MidnightPurple).then(|| theme.colors().2));
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            &data.rgba,
            data.width,
            data.height,
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    // Windows accepts a PNG icon resource directly. Keep the handle alive while installed.
    let icon =
        unsafe { CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x30000, 64, 64, 0) };
    if icon.is_null() {
        None
    } else {
        Some(OwnedIcon(icon as isize))
    }
}
impl Taskbar {
    pub fn sync(&mut self, frame: &eframe::Frame, theme: Theme) {
        let Ok(handle) = frame.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return;
        };
        self.install(win.hwnd.get(), theme);
    }
    fn install(&mut self, hwnd: isize, theme: Theme) {
        let key = (hwnd, theme);
        if self.current == Some(key) {
            return;
        }
        if let Some(icon) = large_icon(theme) {
            // WM_SETICON borrows this handle. Only release icons created here.
            unsafe {
                SendMessageW(key.0 as HWND, WM_SETICON, ICON_BIG as usize, icon.0);
            }
            self.owned = Some(icon);
            self.current = Some(key);
        }
    }
}
#[test]
fn windows_accepts_themed_icons() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WM_GETICON};
    let class: Vec<_> = "STATIC\0".encode_utf16().collect();
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    assert!(!hwnd.is_null());
    let mut taskbar = Taskbar::default();
    let mut last = 0;
    for theme in [
        Theme::MidnightPurple,
        Theme::OceanBlue,
        Theme::CinemaRed,
        Theme::Emerald,
    ] {
        taskbar.install(hwnd as isize, theme);
        let current = unsafe { SendMessageW(hwnd, WM_GETICON, ICON_BIG as usize, 0) };
        assert_ne!(current, last);
        assert_eq!(current, taskbar.owned.as_ref().unwrap().0);
        last = current;
    }
    unsafe {
        DestroyWindow(hwnd);
    }
}
