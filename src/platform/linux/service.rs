//! The tray icon, global hotkeys, commands from other launches and desktop
//! changes. Each has its own thread, as each waits for something different.

use std::{
    io::{BufRead, BufReader, Read},
    os::unix::net::UnixListener,
    path::PathBuf,
    sync::{Mutex, mpsc},
    time::Duration,
};

use ksni::{
    Icon, MenuItem, OfflineReason, ToolTip, Tray,
    blocking::{Handle, TrayMethods},
    menu::StandardItem,
};
use zbus::{MatchRule, blocking::MessageIterator, message::Type};

use super::{hotkeys::Hotkeys, package, portal};
use crate::{
    config::Config,
    error::Result,
    input::{Remote, bindings},
    platform::{MENU, Part, Signal, Sink},
    ui::mark,
};

enum Order {
    Tray(bool),
    Tip(String),
}

pub struct Service {
    tray: mpsc::Sender<Order>,
    shown: Mutex<(bool, String)>,
    hotkeys: Hotkeys,
    socket: PathBuf,
}

impl Service {
    pub fn start(cfg: &Config, sink: Sink) -> Result<Self> {
        let socket = super::socket()?;
        // Left over from a crash: holding the lock means nobody else uses it.
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)?;
        let s = sink.clone();
        std::thread::Builder::new().name("commands".into()).spawn(move || listen(&listener, &s))?;
        let s = sink.clone();
        std::thread::Builder::new().name("desktop".into()).spawn(move || watch_desktop(&s))?;
        let (tray, orders) = mpsc::channel();
        let s = sink.clone();
        std::thread::Builder::new().name("tray".into()).spawn(move || run_tray(&orders, &s))?;
        let s = Self { tray, shown: Mutex::new((false, "Spark Media Flyout".into())), hotkeys: Hotkeys::new(sink), socket };
        s.configure(cfg);
        Ok(s)
    }

    pub fn configure(&self, cfg: &Config) {
        let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        if shown.0 != cfg.general.show_tray_icon {
            shown.0 = cfg.general.show_tray_icon;
            let _ = self.tray.send(Order::Tray(shown.0));
        }
        self.hotkeys.bind(bindings(cfg));
    }

    /// The text shown when hovering the tray icon.
    pub fn tooltip(&self, text: &str) {
        let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        if shown.1 != text {
            shown.1 = text.to_owned();
            let _ = self.tray.send(Order::Tip(text.to_owned()));
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket);
    }
}

/// Receives commands from other launches, one line each.
fn listen(listener: &UnixListener, sink: &Sink) {
    for s in listener.incoming() {
        let Ok(s) = s else { continue };
        let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
        let mut line = String::new();
        if BufReader::new(s.take(64)).read_line(&mut line).is_err() {
            continue;
        }
        match Remote::parse(line.trim()) {
            Some(r) => sink(Signal::Remote(r)),
            None => log::warn!("unknown command {:?}", line.trim()),
        }
    }
}

/// Reports changes of theme, accent and motion preference.
fn watch_desktop(sink: &Sink) {
    let watch = || -> zbus::Result<()> {
        let bus = portal::bus()?;
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.portal.Settings")?
            .member("SettingChanged")?
            .build();
        let changes = MessageIterator::for_match_rule(rule, &bus, None)?;
        // The first answer may have come too late for the start.
        if super::read_desktop() {
            sink(Signal::Desktop);
        }
        for m in changes {
            let m = m?;
            let (group, key, _): (String, String, zbus::zvariant::OwnedValue) = m.body().deserialize()?;
            let ours = ["color-scheme", "accent-color", "reduced-motion", "gtk-theme", "enable-animations"];
            if (group == "org.freedesktop.appearance" || group == "org.gnome.desktop.interface") && ours.contains(&key.as_str()) {
                sink(Signal::Desktop);
            }
        }
        Ok(())
    };
    if let Err(e) = watch() {
        log::info!("desktop changes are not followed: {e}");
    }
}

struct FlyoutTray {
    sink: Sink,
    tip: String,
    icons: Vec<Icon>,
}

impl Tray for FlyoutTray {
    fn id(&self) -> String {
        super::APP_ID.into()
    }
    fn title(&self) -> String {
        "Spark Media Flyout".into()
    }
    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons.clone()
    }
    fn tool_tip(&self) -> ToolTip {
        // Markup is allowed here, so titles have to be escaped.
        let title = self.tip.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        ToolTip { title, ..ToolTip::default() }
    }
    fn activate(&mut self, _: i32, _: i32) {
        (self.sink)(Signal::TrayClick);
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let item = |(r, text): (Remote, &str)| {
            StandardItem {
                label: text.into(),
                activate: Box::new(move |t: &mut Self| (t.sink)(Signal::Remote(r))),
                ..Default::default()
            }
            .into()
        };
        MENU.iter().map(|i| i.map_or(MenuItem::Separator, item)).collect()
    }
    fn watcher_online(&self) {
        (self.sink)(Signal::Problem(Part::Tray, None));
    }
    fn watcher_offline(&self, reason: OfflineReason) -> bool {
        log::info!("no tray: {reason:?}");
        let text = "This desktop has no tray. On GNOME, the AppIndicator extension adds one.";
        (self.sink)(Signal::Problem(Part::Tray, Some(text.into())));
        // Stay, as it may still appear.
        true
    }
}

fn icons() -> Vec<Icon> {
    [22, 32, 48]
        .map(|side| {
            let mut data = mark::render(side).into_raw();
            // RGBA to ARGB, in network byte order.
            data.chunks_exact_mut(4).for_each(|p| p.rotate_right(1));
            Icon { width: side as i32, height: side as i32, data }
        })
        .into()
}

fn run_tray(orders: &mpsc::Receiver<Order>, sink: &Sink) {
    let mut tray: Option<Handle<FlyoutTray>> = None;
    let mut tip = "Spark Media Flyout".to_owned();
    for o in orders {
        match o {
            Order::Tip(t) => {
                tip = t;
                if let Some(h) = &tray {
                    h.update(|t| t.tip.clone_from(&tip));
                }
            }
            Order::Tray(true) => {
                let t = FlyoutTray { sink: sink.clone(), tip: tip.clone(), icons: icons() };
                match t.assume_sni_available(true).disable_dbus_name(package::flatpak()).spawn() {
                    Ok(h) => tray = Some(h),
                    Err(e) => {
                        log::warn!("cannot add a tray icon: {e}");
                        let text = format!("The tray icon could not be added: {e}");
                        sink(Signal::Problem(Part::Tray, Some(text)));
                    }
                }
            }
            Order::Tray(false) => {
                if let Some(h) = tray.take() {
                    h.shutdown().wait();
                }
                sink(Signal::Problem(Part::Tray, None));
            }
        }
    }
}
