//! One hidden window on its own thread that owns the tray icon and the global
//! hotkeys, and hears from other launches and about desktop changes.

use std::{
    sync::{Arc, Mutex, mpsc},
    thread::JoinHandle,
};

use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{
                HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
            },
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT,
                NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONDATAW_0, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
                DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, HICON,
                MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON,
                SetForegroundWindow, SetMenuDefaultItem, SetWindowLongPtrW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
                TrackPopupMenu, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_DWMCOLORIZATIONCOLORCHANGED,
                WM_HOTKEY, WM_NULL, WM_SETTINGCHANGE, WNDCLASSW, WS_POPUP,
            },
        },
    },
    core::{HSTRING, w},
};

use super::CLASS;
use crate::{
    config::Config,
    error::{Error, Result},
    input::{Hotkey, Remote, bindings},
    platform::{MENU, Part, Signal, Sink},
    ui::mark,
};

/// From another launch; `wParam` indexes [`Remote::ALL`].
pub const WM_REMOTE: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
const WM_CONFIGURE: u32 = WM_APP + 3;

/// What the owner wants, picked up by the thread on `WM_CONFIGURE`.
#[derive(Clone, Default, PartialEq)]
struct Wanted {
    tray: bool,
    tip: String,
    hotkeys: Vec<(Remote, Hotkey)>,
}

pub struct Service {
    /// The window handle as a number, since handles are not `Send`.
    window: isize,
    wanted: Arc<Mutex<Wanted>>,
    thread: Option<JoinHandle<()>>,
}

impl Service {
    pub fn start(cfg: &Config, sink: Sink) -> Result<Self> {
        let wanted = Arc::new(Mutex::new(wanted(cfg, "Spark Media Flyout".into())));
        let (tx, rx) = mpsc::channel();
        let shared = wanted.clone();
        let thread = std::thread::Builder::new().name("service".into()).spawn(move || unsafe { run(shared, sink, &tx) })?;
        let window = rx
            .recv()
            .map_err(|_| Error::Platform("the background service stopped".into()))?
            .map_err(|e| Error::Platform(format!("the background service did not start: {e}")))?;
        let s = Self { window, wanted, thread: Some(thread) };
        s.post(WM_CONFIGURE);
        Ok(s)
    }

    pub fn configure(&self, cfg: &Config) {
        self.update(|w| *w = wanted(cfg, std::mem::take(&mut w.tip)));
    }

    /// The text shown when hovering the tray icon.
    pub fn tooltip(&self, text: &str) {
        self.update(|w| w.tip = text.to_owned());
    }

    fn update(&self, f: impl FnOnce(&mut Wanted)) {
        let mut w = self.wanted.lock().unwrap_or_else(|e| e.into_inner());
        let old = w.clone();
        f(&mut w);
        if *w != old {
            self.post(WM_CONFIGURE);
        }
    }

    fn post(&self, message: u32) {
        let window = HWND(self.window as *mut _);
        if let Err(e) = unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) } {
            log::warn!("the background service does not answer: {e}");
        }
    }
}

impl Drop for Service {
    /// Waits for the thread so the tray icon is really gone.
    fn drop(&mut self) {
        self.post(WM_CLOSE);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn wanted(cfg: &Config, tip: String) -> Wanted {
    Wanted { tray: cfg.general.show_tray_icon, tip, hotkeys: bindings(cfg) }
}

/// The thread's state, reached through the window's user data.
struct Host {
    window: HWND,
    wanted: Arc<Mutex<Wanted>>,
    sink: Sink,
    icon: HICON,
    in_tray: bool,
    bound: Vec<(Remote, Hotkey)>,
    /// Broadcast when Explorer restarts and forgets all icons.
    taskbar_created: u32,
}

unsafe fn run(wanted: Arc<Mutex<Wanted>>, sink: Sink, tx: &mpsc::Sender<windows::core::Result<isize>>) {
    unsafe {
        let made = (|| {
            let module: HINSTANCE = GetModuleHandleW(None)?.into();
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module,
                lpszClassName: CLASS,
                ..Default::default()
            });
            // A real top-level window, since message-only ones get no broadcasts.
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS,
                w!("Spark Media Flyout"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module),
                None,
            )
        })();
        let window = match made {
            Ok(w) => w,
            Err(e) => {
                let _ = tx.send(Err(e));
                return;
            }
        };
        let host = Box::new(Host {
            window,
            wanted,
            sink,
            icon: icon(),
            in_tray: false,
            bound: Vec::new(),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
        });
        SetWindowLongPtrW(window, GWLP_USERDATA, Box::into_raw(host) as isize);
        let _ = tx.send(Ok(window.0 as isize));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
}

fn icon() -> HICON {
    unsafe {
        let side = GetSystemMetrics(SM_CXSMICON).max(16);
        let mut image = mark::render(side as u32).into_raw();
        image.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
        // The mask is ignored for 32-bit images with alpha, but must exist.
        let mask = vec![0u8; ((side + 15) / 16 * 2 * side) as usize];
        CreateIcon(None, side, side, 1, 32, mask.as_ptr(), image.as_ptr()).unwrap_or_default()
    }
}

unsafe extern "system" fn procedure(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let host = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Host;
        if let Some(h) = host.as_mut() {
            match msg {
                WM_CONFIGURE => h.apply(),
                WM_HOTKEY => {
                    if let Some((r, _)) = h.bound.get(wp.0) {
                        (h.sink)(Signal::Remote(*r));
                    }
                }
                WM_REMOTE => {
                    if let Some((_, r)) = Remote::ALL.get(wp.0) {
                        (h.sink)(Signal::Remote(*r));
                    }
                }
                WM_TRAY => match lp.0 as u32 & 0xFFFF {
                    NIN_SELECT => (h.sink)(Signal::TrayClick),
                    WM_CONTEXTMENU => h.menu((wp.0 & 0xFFFF) as i16, (wp.0 >> 16 & 0xFFFF) as i16),
                    _ => {}
                },
                WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => (h.sink)(Signal::Desktop),
                WM_CLOSE => {
                    h.clear();
                    let _ = DestroyWindow(window);
                    return LRESULT(0);
                }
                WM_DESTROY => {
                    SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                    drop(Box::from_raw(host));
                    PostQuitMessage(0);
                }
                m if m == h.taskbar_created => {
                    h.in_tray = false;
                    h.apply();
                }
                _ => {}
            }
        }
        DefWindowProcW(window, msg, wp, lp)
    }
}

impl Host {
    fn data(&self, tip: &str) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_TRAY,
            hIcon: self.icon,
            Anonymous: NOTIFYICONDATAW_0 { uVersion: NOTIFYICON_VERSION_4 },
            ..Default::default()
        };
        // Cut on a character boundary and leave the terminating zero.
        let mut n = 0;
        for c in tip.chars() {
            let mut b = [0; 2];
            let u = c.encode_utf16(&mut b);
            if n + u.len() >= d.szTip.len() {
                break;
            }
            d.szTip[n..n + u.len()].copy_from_slice(u);
            n += u.len();
        }
        d
    }

    /// Brings the tray icon and hotkeys in line with what is wanted.
    fn apply(&mut self) {
        let want = self.wanted.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let data = self.data(&want.tip);
        unsafe {
            if want.tray && !self.in_tray {
                self.in_tray = Shell_NotifyIconW(NIM_ADD, &data).as_bool();
                if self.in_tray {
                    let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
                }
                let problem = (!self.in_tray).then(|| "The tray icon could not be added.".to_owned());
                (self.sink)(Signal::Problem(Part::Tray, problem));
            } else if want.tray {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
            } else if self.in_tray {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                self.in_tray = false;
            }
        }
        if want.hotkeys != self.bound {
            self.unbind();
            let mut taken = Vec::new();
            for (i, (remote, k)) in want.hotkeys.iter().enumerate() {
                let mut m = HOT_KEY_MODIFIERS(0);
                for (on, flag) in [(k.ctrl, MOD_CONTROL), (k.alt, MOD_ALT), (k.shift, MOD_SHIFT), (k.logo, MOD_WIN)] {
                    if on {
                        m |= flag;
                    }
                }
                // Holding a volume key should keep changing the volume.
                if !matches!(remote, Remote::VolumeUp | Remote::VolumeDown) {
                    m |= MOD_NOREPEAT;
                }
                if unsafe { RegisterHotKey(Some(self.window), i as i32, m, k.virtual_key()) }.is_err() {
                    taken.push(k.to_string());
                }
            }
            self.bound = want.hotkeys;
            let problem = (!taken.is_empty()).then(|| format!("Another app already uses {}.", taken.join(" and ")));
            (self.sink)(Signal::Problem(Part::Hotkeys, problem));
        }
    }

    fn unbind(&mut self) {
        for i in 0..self.bound.len() {
            // Fails for the ones that were never granted.
            let _ = unsafe { UnregisterHotKey(Some(self.window), i as i32) };
        }
        self.bound.clear();
    }

    fn clear(&mut self) {
        self.unbind();
        unsafe {
            if self.in_tray {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.data(""));
            }
            let _ = DestroyIcon(self.icon);
        }
    }

    fn menu(&self, x: i16, y: i16) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            for (i, item) in MENU.iter().enumerate() {
                let _ = match item {
                    Some((_, text)) => AppendMenuW(menu, MF_STRING, i + 1, &HSTRING::from(*text)),
                    None => AppendMenuW(menu, MF_SEPARATOR, 0, None),
                };
            }
            let _ = SetMenuDefaultItem(menu, 1, 0);
            // Without this the menu stays open when something else is clicked.
            let _ = SetForegroundWindow(self.window);
            let flags = TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY;
            let picked = TrackPopupMenu(menu, flags, x.into(), y.into(), None, self.window, None);
            let _ = PostMessageW(Some(self.window), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            if let Some(Some((r, _))) = (picked.0 as usize).checked_sub(1).and_then(|i| MENU.get(i)) {
                (self.sink)(Signal::Remote(*r));
            }
        }
    }
}
