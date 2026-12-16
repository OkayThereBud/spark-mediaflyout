//! Windows: GSMTC media sessions, WASAPI volume, notification area, global
//! hotkeys and the window styles a flyout needs.

mod audio;
mod dialog;
pub mod media;
mod service;

use std::{path::PathBuf, sync::OnceLock};

use egui::Color32;
use image::RgbaImage;
use windows::{
    UI::ViewManagement::{UIColorType, UISettings},
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError, HWND, LPARAM, POINT, WPARAM},
        Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
            DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, HALFTONE, HMONITOR, MONITORINFO, ReleaseDC, SRCCOPY, SelectObject,
            SetBrushOrgEx, SetStretchBltMode, StretchBlt,
        },
        System::{
            Console::{ATTACH_PARENT_PROCESS, AttachConsole},
            Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW},
            Threading::CreateMutexW,
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON},
            Shell::{
                QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState, ShellExecuteW,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, FindWindowW, GW_HWNDPREV, GWL_EXSTYLE, GetClassNameW, GetCursorPos, GetWindow,
                GetWindowLongPtrW, GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST, PostMessageW, SW_HIDE,
                SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow,
                SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, ShowWindow, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
                WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};
use winit::{
    event_loop::EventLoopBuilder,
    monitor::MonitorHandle,
    platform::windows::{MonitorHandleExtWindows, WindowAttributesExtWindows},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowAttributes},
};

use super::{Pointer, Sink, launch_command};
use crate::{
    config::Config,
    error::{Error, Result},
    flyout::Desktop,
    input::Remote,
    ui::backdrop::{PixelRect, Snapshot},
};
pub use dialog::pick_file;
pub use service::Service;

/// The service window's class, which other launches look for.
const CLASS: PCWSTR = w!("SparkMediaflyout.Service");

/// Adapts the event loop to the platform.
pub fn event_loop<T: 'static>(_: &mut EventLoopBuilder<T>, _: &Config) {}

/// Lets command line output reach the terminal that started us.
pub fn attach_console() {
    // Fails without a parent console, which is the normal case.
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Becomes the one running instance. False if there already is one.
pub fn claim() -> bool {
    static LOCK: OnceLock<bool> = OnceLock::new();
    *LOCK.get_or_init(|| unsafe {
        // The handle stays open until the process ends, which is the lock.
        let made = CreateMutexW(None, false, w!("Local\\SparkMediaflyout.Instance"));
        made.is_ok() && GetLastError() != ERROR_ALREADY_EXISTS
    })
}

/// Passes `command` to the running instance.
pub fn hand_over(command: Remote) -> Result<()> {
    let index = Remote::ALL.iter().position(|(_, r)| *r == command).unwrap_or(0);
    // The other instance may still be starting.
    for _ in 0..40 {
        unsafe {
            if let Ok(w) = FindWindowW(CLASS, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(w, Some(&mut pid));
                // We were started by the user, so it may come to the front.
                let _ = AllowSetForegroundWindow(pid);
                PostMessageW(Some(w), service::WM_REMOTE, WPARAM(index), LPARAM(0))?;
                return Ok(());
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err(Error::Platform("the running instance does not answer".into()))
}

/// Theme, accent and motion preference. `dark` is the theme the accent will be
/// seen on, if the user has fixed it.
pub fn desktop(dark: Option<bool>) -> Desktop {
    let read = || -> windows::core::Result<Desktop> {
        let ui = UISettings::new()?;
        let bg = ui.GetColorValue(UIColorType::Background)?;
        let system_dark = u32::from(bg.R) + u32::from(bg.G) + u32::from(bg.B) < 384;
        // The shades Windows itself uses for accents on either theme.
        let shade = if dark.unwrap_or(system_dark) { UIColorType::AccentLight2 } else { UIColorType::AccentDark1 };
        let c = ui.GetColorValue(shade)?;
        Ok(Desktop { dark: system_dark, accent: Color32::from_rgb(c.R, c.G, c.B), reduce_motion: !ui.AnimationsEnabled()? })
    };
    read().unwrap_or_else(|e| {
        log::warn!("cannot read the desktop's colours: {e}");
        Desktop::default()
    })
}

pub fn pointer() -> Option<Pointer> {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p).ok()?;
        // The low bit catches clicks shorter than our polling interval.
        let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| GetAsyncKeyState(k.0.into()) != 0);
        Some(Pointer { x: p.x, y: p.y, pressed })
    }
}

/// The part of a monitor not covered by the taskbar.
pub fn work_area(m: &MonitorHandle) -> PixelRect {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let ok = unsafe { GetMonitorInfoW(HMONITOR(m.hmonitor() as *mut _), &mut info) };
    if ok.as_bool() {
        let r = info.rcWork;
        return PixelRect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top };
    }
    super::whole(m)
}

/// A reduced picture of part of the screen, at most `side` pixels wide.
pub fn capture(area: PixelRect, side: u32) -> Option<Snapshot> {
    if area.w <= 0 || area.h <= 0 {
        return None;
    }
    let w = (side as i32).min(area.w);
    let h = (area.h * w / area.w).max(1);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let lines = unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bitmap.into());
        // Averages all source pixels instead of skipping most of them.
        SetStretchBltMode(dc, HALFTONE);
        let _ = SetBrushOrgEx(dc, 0, 0, None);
        let copied = StretchBlt(dc, 0, 0, w, h, Some(screen), area.x, area.y, area.w, area.h, SRCCOPY).as_bool();
        SelectObject(dc, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = if copied {
            GetDIBits(dc, bitmap, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS)
        } else {
            0
        };
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        lines
    };
    if lines == 0 {
        // Happens on the secure desktop and while the screen is locked.
        log::debug!("the screen could not be captured");
        return None;
    }
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        p[3] = 255;
    }
    Some(Snapshot { image: RgbaImage::from_raw(w as u32, h as u32, pixels)?, area })
}

/// Whether a game, video or presentation has the whole screen.
pub fn fullscreen() -> bool {
    unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|s| [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&s))
}

/// Windows-specific creation settings for the flyout.
pub fn window_attributes(a: WindowAttributes, _: &Config) -> WindowAttributes {
    a.with_no_redirection_bitmap(true).with_undecorated_shadow(false).with_drag_and_drop(false)
}

fn hwnd(w: &Window) -> Option<HWND> {
    match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// Whether the flyout's margin has to stay within the monitor.
pub fn stay_on_screen() -> bool {
    false
}

/// Whether a hidden window can be shown again.
pub fn can_hide() -> bool {
    true
}

// The flyout is shown, hidden and raised here rather than through winit, which
// activates a window whenever one of its flags changes.

/// Shows the flyout, taking the keyboard focus only if asked to.
pub fn show(w: &Window, focused: bool) {
    let Some(h) = hwnd(w) else { return };
    unsafe {
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        if GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize != 0 {
            raise(h);
        }
    }
    if focused {
        focus(w);
    }
}

pub fn hide(w: &Window) {
    if let Some(h) = hwnd(w) {
        unsafe {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
}

pub fn focus(w: &Window) {
    if let Some(h) = hwnd(w)
        && !unsafe { SetForegroundWindow(h) }.as_bool()
    {
        log::debug!("Windows did not let the flyout take the focus");
    }
}

/// Puts the flyout on top of the other windows that stay on top.
fn raise(h: HWND) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    if let Err(e) = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) } {
        log::debug!("cannot raise the flyout: {e}");
    }
}

/// The taskbar stays on top as well and comes forward whenever it is used.
/// Other windows above the flyout, such as menus, are left there.
pub fn keep_above_taskbar(w: &Window) {
    let Some(own) = hwnd(w) else { return };
    let mut h = own;
    // Bounded, as the order can change while walking it.
    for _ in 0..200 {
        let Ok(above) = (unsafe { GetWindow(h, GW_HWNDPREV) }) else { return };
        h = above;
        let mut name = [0u16; 32];
        let n = unsafe { GetClassNameW(h, &mut name) } as usize;
        if ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
            return raise(own);
        }
    }
}

/// Applies the window settings. Also used when they change.
pub fn prepare(w: &Window, cfg: &Config) {
    let Some(h) = hwnd(w) else { return };
    unsafe {
        // Tool windows appear in neither the taskbar nor Alt+Tab.
        let (tool, app) = (WS_EX_TOOLWINDOW.0 as isize, WS_EX_APPWINDOW.0 as isize);
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE) & !(tool | app);
        SetWindowLongPtrW(h, GWL_EXSTYLE, style | if cfg.window.show_in_taskbar { app } else { tool });
        let order = if cfg.window.always_on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        if let Err(e) = SetWindowPos(h, Some(order), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) {
            log::warn!("cannot change the window order: {e}");
        }
        // The flyout animates itself; the system's own fade on hiding shows
        // as a flash of the window.
        let off = windows::core::BOOL::from(true);
        let size = size_of_val(&off) as u32;
        if let Err(e) = DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED, (&raw const off).cast(), size) {
            log::debug!("cannot turn off window transitions: {e}");
        }
        let affinity = if cfg.windows.hide_from_capture { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        if let Err(e) = SetWindowDisplayAffinity(h, affinity) {
            log::warn!("cannot change screen capture visibility: {e}");
        }
    }
}

/// Lets clicks fall through the window to whatever is below it.
///
/// Done by hand because winit re-shows, and so activates, the window when this
/// changes.
pub fn click_through(w: &Window, through: bool) {
    let Some(h) = hwnd(w) else { return };
    let bits = (WS_EX_TRANSPARENT | WS_EX_LAYERED).0 as isize;
    unsafe {
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let new = if through { style | bits } else { style & !bits };
        if new != style {
            SetWindowLongPtrW(h, GWL_EXSTYLE, new);
        }
    }
}

/// The file to start this program with.
pub(super) fn program() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

/// Starts, or stops starting, with the session.
pub fn set_autostart(on: bool, _: &Sink) -> Result<()> {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("SparkMediaflyout");
    let status = if on {
        let parts: Vec<_> =
            launch_command()?.iter().map(|p| if p.starts_with("--") { p.clone() } else { format!("\"{p}\"") }).collect();
        let text: Vec<u16> = parts.join(" ").encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(text.as_ptr().cast()), text.len() as u32 * 2) }
    } else {
        let s = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) };
        if s == ERROR_FILE_NOT_FOUND { Default::default() } else { s }
    };
    status.ok().map_err(|e| Error::Platform(format!("Starting with Windows could not be changed: {e}")))
}

/// Opens a file, folder or link with its default program.
pub fn open(target: &str) -> Result<()> {
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL) };
    // Historical API: values above 32 mean success.
    if r.0 as usize > 32 { Ok(()) } else { Err(Error::Platform(format!("Cannot open {target}"))) }
}
