//! Global hotkeys: key grabs on X11, the desktop portal on Wayland.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use x11rb::{
    connection::Connection as _,
    protocol::{
        Event,
        xproto::{ConnectionExt, GrabMode, ModMask},
    },
    rust_connection::RustConnection,
};
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator},
    message::Type,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

use super::portal;
use crate::{
    input::{Hotkey, Remote},
    platform::{Part, Signal, Sink},
};

type Bindings = Vec<(Remote, Hotkey)>;

/// Listens for the hotkeys in whichever way the session offers.
pub struct Hotkeys {
    how: How,
    sink: Sink,
}

enum How {
    X(Arc<Grabs>),
    Portal(Arc<Shortcuts>),
    None,
}

impl Hotkeys {
    pub fn new(sink: Sink) -> Self {
        // Under XWayland, grabs only work while an X window has the focus.
        let how = if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) {
            How::Portal(Arc::default())
        } else {
            match Grabs::start(&sink) {
                Ok(g) => How::X(g),
                Err(e) => {
                    log::warn!("global hotkeys are unavailable: {e}");
                    How::None
                }
            }
        };
        Self { how, sink }
    }

    /// Replaces all hotkeys.
    pub fn bind(&self, keys: Bindings) {
        match &self.how {
            How::X(g) => g.bind(keys, &self.sink),
            How::Portal(s) => s.bind(keys, &self.sink),
            How::None => {
                let text = (!keys.is_empty()).then(|| ADVICE.to_owned());
                (self.sink)(Signal::Problem(Part::Hotkeys, text));
            }
        }
    }
}

const ADVICE: &str = "This desktop does not let apps register hotkeys. Add a keyboard shortcut for the command \
                      \"spark-mediaflyout toggle\" in its settings instead.";

/// Modifiers that must not matter: Caps Lock and, as usual, Num Lock on Mod2.
const LOCKS: [u16; 4] = [0, 1 << 1, 1 << 4, 1 << 1 | 1 << 4];

struct Grab {
    remote: Remote,
    codes: Vec<u8>,
    modifiers: u16,
}

struct Grabs {
    conn: RustConnection,
    root: u32,
    wanted: Mutex<Bindings>,
    active: Mutex<Vec<Grab>>,
}

type Answer<T> = Result<T, Box<dyn std::error::Error>>;

impl Grabs {
    fn start(sink: &Sink) -> Answer<Arc<Self>> {
        let (conn, screen) = x11rb::connect(None)?;
        let root = conn.setup().roots[screen].root;
        let g = Arc::new(Self { conn, root, wanted: Mutex::default(), active: Mutex::default() });
        let (me, sink) = (g.clone(), sink.clone());
        std::thread::Builder::new().name("hotkeys".into()).spawn(move || me.run(&sink))?;
        Ok(g)
    }

    fn bind(&self, keys: Bindings, sink: &Sink) {
        let mut wanted = self.wanted.lock().unwrap_or_else(|e| e.into_inner());
        if *wanted != keys {
            *wanted = keys;
            self.grab(&wanted, sink);
        }
    }

    fn grab(&self, keys: &Bindings, sink: &Sink) {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        for g in active.drain(..) {
            for (code, lock) in g.codes.iter().flat_map(|c| LOCKS.map(|l| (*c, l))) {
                let _ = self.conn.ungrab_key(code, self.root, ModMask::from(g.modifiers | lock));
            }
        }
        let mut taken = Vec::new();
        for (remote, k) in keys {
            let mut modifiers = 0;
            for (on, flag) in [(k.ctrl, ModMask::CONTROL), (k.alt, ModMask::M1), (k.shift, ModMask::SHIFT), (k.logo, ModMask::M4)]
            {
                if on {
                    modifiers |= u16::from(flag);
                }
            }
            let g = Grab { remote: *remote, codes: self.codes(k.keysym()).unwrap_or_default(), modifiers };
            let mut fine = !g.codes.is_empty();
            for (code, lock) in g.codes.iter().flat_map(|c| LOCKS.map(|l| (*c, l))) {
                let mask = ModMask::from(modifiers | lock);
                let asked = self.conn.grab_key(false, self.root, mask, code, GrabMode::ASYNC, GrabMode::ASYNC);
                fine &= asked.is_ok_and(|c| c.check().is_ok());
            }
            if !fine {
                taken.push(k.to_string());
            }
            active.push(g);
        }
        let _ = self.conn.flush();
        let text = (!taken.is_empty()).then(|| format!("Another app already uses {}.", taken.join(" and ")));
        sink(Signal::Problem(Part::Hotkeys, text));
    }

    /// The physical keys that produce a symbol on the current layout.
    fn codes(&self, keysym: u32) -> Answer<Vec<u8>> {
        let s = self.conn.setup();
        let (min, count) = (s.min_keycode, s.max_keycode - s.min_keycode + 1);
        let m = self.conn.get_keyboard_mapping(min, count)?.reply()?;
        let rows = || m.keysyms.chunks(m.keysyms_per_keycode.max(1).into()).zip(min..=s.max_keycode);
        let on_level =
            |level: usize| rows().filter(|(r, _)| r.get(level) == Some(&keysym)).map(|(_, code)| code).collect::<Vec<u8>>();
        // Digits need Shift on some layouts; the key is what counts.
        let plain = on_level(0);
        Ok(if plain.is_empty() { on_level(1) } else { plain })
    }

    fn run(&self, sink: &Sink) {
        // Holding a key produces release and press events with equal times.
        let mut released = (0, 0);
        loop {
            match self.conn.wait_for_event() {
                Ok(Event::KeyRelease(e)) => released = (e.detail, e.time),
                Ok(Event::KeyPress(e)) => {
                    let repeated = released == (e.detail, e.time);
                    let mask = u16::from(ModMask::CONTROL | ModMask::SHIFT | ModMask::M1 | ModMask::M4);
                    let pressed = u16::from(e.state) & mask;
                    let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
                    let hit = active.iter().find(|g| g.modifiers == pressed && g.codes.contains(&e.detail));
                    let remote = hit.map(|g| g.remote);
                    drop(active);
                    // Holding a volume key should keep changing the volume.
                    if let Some(r) = remote.filter(|r| !repeated || matches!(r, Remote::VolumeUp | Remote::VolumeDown)) {
                        sink(Signal::Remote(r));
                    }
                }
                Ok(Event::MappingNotify(_)) => {
                    let wanted = self.wanted.lock().unwrap_or_else(|e| e.into_inner());
                    self.grab(&wanted, sink);
                }
                Ok(_) => {}
                Err(e) => return log::warn!("global hotkeys stopped: {e}"),
            }
        }
    }
}

/// Shortcuts through the portal. The user confirms them in a system dialog.
#[derive(Default)]
struct Shortcuts(Mutex<PortalState>);

#[derive(Default)]
struct PortalState {
    /// Ignore activations, for instance while a new hotkey is being typed.
    paused: bool,
    bound: Bindings,
    session: Option<OwnedObjectPath>,
    listening: bool,
    /// Counts requests, so that a late answer to an old one is dropped.
    round: u32,
}

const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

impl Shortcuts {
    fn bind(self: &Arc<Self>, keys: Bindings, sink: &Sink) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.paused = keys.is_empty();
        // Every change opens a dialog, so ask only when it is really needed.
        if keys.is_empty() || keys == s.bound {
            return;
        }
        s.bound.clone_from(&keys);
        s.round += 1;
        let (round, me, sink) = (s.round, self.clone(), sink.clone());
        drop(s);
        let body = move || {
            let text = match me.register(round, &keys, &sink) {
                Ok(None) => None,
                Ok(text) => text,
                Err(e) => {
                    log::info!("no global shortcuts from the desktop portal: {e}");
                    Some(ADVICE.to_owned())
                }
            };
            sink(Signal::Problem(Part::Hotkeys, text));
        };
        if let Err(e) = std::thread::Builder::new().name("shortcuts".into()).spawn(body) {
            log::error!("cannot register shortcuts: {e}");
        }
    }

    /// Registers the keys. Returns a message if not all were accepted.
    fn register(self: &Arc<Self>, round: u32, keys: &Bindings, sink: &Sink) -> zbus::Result<Option<String>> {
        let bus = portal::bus()?;
        // Newer portals want to know who is asking; older ones lack this.
        if let Ok(p) = portal::proxy(&bus, "org.freedesktop.host.portal.Registry") {
            let none: portal::Options = HashMap::new();
            if let Err(e) = p.call_method("Register", &(super::APP_ID, none)) {
                log::debug!("not registered with the portal: {e}");
            }
        }
        let p = portal::proxy(&bus, SHORTCUTS)?;
        self.listen(&bus, sink)?;

        let answer = portal::request(&bus, |token| {
            let options: portal::Options =
                HashMap::from([("handle_token", Value::from(token)), ("session_handle_token", Value::from(portal::token()))]);
            p.call("CreateSession", &(options,))
        })?;
        let handle = answer.and_then(|mut a| a.remove("session_handle")).and_then(|v| match &*v {
            Value::Str(s) => OwnedObjectPath::try_from(s.as_str()).ok(),
            Value::ObjectPath(p) => Some(p.to_owned().into()),
            _ => None,
        });
        let handle = handle.ok_or_else(|| zbus::Error::Failure("no session".into()))?;
        {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if s.round != round {
                close(&bus, &handle);
                return Ok(None);
            }
            if let Some(old) = s.session.replace(handle.clone()) {
                close(&bus, &old);
            }
        }

        let list: Vec<(&str, portal::Options)> = keys
            .iter()
            .map(|(r, k)| {
                let options =
                    HashMap::from([("description", Value::from(label(*r))), ("preferred_trigger", Value::from(trigger(k)))]);
                (r.name(), options)
            })
            .collect();
        let answer = portal::request(&bus, |token| {
            let options: portal::Options = HashMap::from([("handle_token", Value::from(token))]);
            p.call("BindShortcuts", &(&handle, list, "", options))
        })?;
        let Some(mut answer) = answer else {
            return Ok(Some("The hotkeys were not allowed by the desktop.".into()));
        };
        let granted: Vec<(String, HashMap<String, OwnedValue>)> =
            answer.remove("shortcuts").and_then(|v| v.try_into().ok()).unwrap_or_default();
        let missing = keys.iter().filter(|(r, _)| !granted.iter().any(|(n, _)| n == r.name()));
        let missing: Vec<_> = missing.map(|(_, k)| k.to_string()).collect();
        Ok((!missing.is_empty()).then(|| format!("The desktop did not accept {}.", missing.join(" and "))))
    }

    /// Starts the thread that hears about pressed shortcuts, once.
    fn listen(self: &Arc<Self>, bus: &Connection, sink: &Sink) -> zbus::Result<()> {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if s.listening {
            return Ok(());
        }
        let rule = MatchRule::builder().msg_type(Type::Signal).interface(SHORTCUTS)?.member("Activated")?.build();
        let presses = MessageIterator::for_match_rule(rule, bus, None)?;
        let (me, sink) = (self.clone(), sink.clone());
        let body = move || {
            for m in presses.flatten() {
                let body = m.body();
                let Ok((session, name, ..)) = body.deserialize::<(ObjectPath<'_>, String, u64, HashMap<String, OwnedValue>)>()
                else {
                    continue;
                };
                let s = me.0.lock().unwrap_or_else(|e| e.into_inner());
                let ours = s.session.as_ref().is_some_and(|o| o.as_str() == session.as_str()) && !s.paused;
                drop(s);
                if let Some(r) = Remote::parse(&name).filter(|_| ours) {
                    sink(Signal::Remote(r));
                }
            }
        };
        std::thread::Builder::new().name("shortcuts".into()).spawn(body).map_err(|e| zbus::Error::Failure(e.to_string()))?;
        s.listening = true;
        Ok(())
    }
}

fn close(bus: &Connection, session: &OwnedObjectPath) {
    let r = bus.call_method(Some(portal::BUS), session, Some("org.freedesktop.portal.Session"), "Close", &());
    if let Err(e) = r {
        log::debug!("cannot close the old shortcut session: {e}");
    }
}

fn label(r: Remote) -> &'static str {
    match r {
        Remote::Toggle => "Open or close the media flyout",
        Remote::PlayPause => "Play or pause",
        Remote::Next => "Next track",
        Remote::Previous => "Previous track",
        Remote::VolumeUp => "Volume up",
        Remote::VolumeDown => "Volume down",
        _ => "Spark Media Flyout",
    }
}

/// The notation of the XDG shortcuts specification, such as `CTRL+ALT+m`.
fn trigger(k: &Hotkey) -> String {
    let mut out = String::new();
    for (on, name) in [(k.ctrl, "CTRL+"), (k.alt, "ALT+"), (k.shift, "SHIFT+"), (k.logo, "LOGO+")] {
        if on {
            out.push_str(name);
        }
    }
    let key = match k.key {
        "Space" => "space",
        "Enter" => "Return",
        "Backspace" => "BackSpace",
        "PageUp" => "Page_Up",
        "PageDown" => "Page_Down",
        "Comma" => "comma",
        "Period" => "period",
        "Minus" => "minus",
        "Equals" => "equal",
        "Slash" => "slash",
        "Semicolon" => "semicolon",
        "Backtick" => "grave",
        one if one.len() == 1 => return out + &one.to_lowercase(),
        other => other,
    };
    out + key
}

#[cfg(test)]
mod tests {
    use super::trigger;

    #[test]
    fn triggers_use_symbol_names() {
        let t = |s: &str| trigger(&s.parse().unwrap());
        assert_eq!(t("Ctrl+Alt+M"), "CTRL+ALT+m");
        assert_eq!(t("Win+Shift+Comma"), "SHIFT+LOGO+comma");
        assert_eq!(t("F9"), "F9");
    }
}
