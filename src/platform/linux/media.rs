//! Media sessions over MPRIS, the D-Bus interface that Linux players share.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant, SystemTime},
};

use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, connection::Builder, fdo::DBusProxy},
    message::Type,
    zvariant::{ObjectPath, OwnedValue, Value},
};

use super::{dialog::file_path, mixer};
use crate::{
    media::{Art, Caps, Command, Event, Options, Playback, Repeat, Request, Session, Track},
    platform::{Signal, Sink},
};

/// A player that does not answer must not hold up the others.
const PATIENCE: Duration = Duration::from_secs(2);
/// How long to leave a player alone after it failed to answer.
const SULK: Duration = Duration::from_secs(15);
const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Repeats whichever player is active under its own name.
const PROXY: &str = "playerctld";
const MAX_COVER: u64 = 16 << 20;

type Properties = HashMap<String, OwnedValue>;

/// Starts the backend thread. Requests go in, events come out of `sink`.
pub fn start(options: Options, sink: Sink) -> mpsc::Sender<Request> {
    let (tx, rx) = mpsc::channel();
    let own = tx.clone();
    let body = move || {
        let mut retry = Duration::from_secs(1);
        let mut options = options;
        loop {
            let error = match Backend::new(options.clone(), &sink, &own) {
                Ok(mut b) => {
                    retry = Duration::from_secs(1);
                    match b.run(&rx) {
                        Ok(()) => return,
                        Err(e) => {
                            options = b.options;
                            e
                        }
                    }
                }
                Err(e) => e,
            };
            log::warn!("media sessions are unavailable: {error}");
            sink(Signal::Media(Event::Failed(format!("The D-Bus session bus is unavailable: {error}"))));
            // Keep draining, so the options stay current.
            let until = Instant::now() + retry;
            while let Some(left) = until.checked_duration_since(Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok(Request::Configure(o)) => options = o,
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            retry = (retry * 2).min(Duration::from_secs(60));
        }
    };
    if let Err(e) = std::thread::Builder::new().name("media".into()).spawn(body) {
        log::error!("cannot start the media thread: {e}");
    }
    tx
}

/// A player on the bus, with what we keep between reports.
struct Tracked {
    /// The bus name without the common prefix.
    id: String,
    name: String,
    can_raise: bool,
    /// When it last started playing, to find the most recent one.
    started: Option<Instant>,
    art: Option<Arc<Art>>,
    /// It did not answer; do not ask again before this.
    silent: Option<Instant>,
}

struct Backend<'a> {
    bus: Connection,
    options: Options,
    sink: &'a Sink,
    tx: &'a mpsc::Sender<Request>,
    tracked: Vec<Tracked>,
    covers: Covers,
    system_volume: Option<f32>,
    /// No mixer tool works, so stop starting them every second.
    no_mixer: bool,
}

impl<'a> Backend<'a> {
    fn new(options: Options, sink: &'a Sink, tx: &'a mpsc::Sender<Request>) -> zbus::Result<Self> {
        let bus = Builder::session()?.method_timeout(PATIENCE).build()?;
        let signal = || MatchRule::builder().msg_type(Type::Signal);
        let rules = [
            signal().path(PATH)?.interface(PROPERTIES)?.member("PropertiesChanged")?.build(),
            signal().path(PATH)?.interface(PLAYER)?.member("Seeked")?.build(),
            signal().interface("org.freedesktop.DBus")?.member("NameOwnerChanged")?.arg0ns(ROOT)?.build(),
        ];
        for rule in rules {
            let messages = MessageIterator::for_match_rule(rule, &bus, None)?;
            let tx = tx.clone();
            let body = move || {
                // Ends when the bus goes away, or with the program.
                for m in messages {
                    if m.is_err() || tx.send(Request::Changed(None)).is_err() {
                        break;
                    }
                }
                let _ = tx.send(Request::Changed(None));
            };
            std::thread::Builder::new().name("mpris".into()).spawn(body).map_err(|e| zbus::Error::Failure(e.to_string()))?;
        }
        Ok(Self { bus, options, sink, tx, tracked: Vec::new(), covers: Covers::default(), system_volume: None, no_mixer: false })
    }

    /// Runs until the program ends, or fails when the bus is lost.
    fn run(&mut self, rx: &mpsc::Receiver<Request>) -> zbus::Result<()> {
        self.publish()?;
        loop {
            // Without a refresh interval this sleeps until something happens.
            let first = match self.options.refresh {
                Some(d) => match rx.recv_timeout(d) {
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                    other => other.ok(),
                },
                None => match rx.recv() {
                    Ok(r) => Some(r),
                    Err(_) => return Ok(()),
                },
            };
            // Players announce a new track as a burst of small changes, and
            // some chatter all the time. Nobody is waiting while we are hidden.
            if matches!(first, Some(Request::Changed(_))) {
                let calm = Duration::from_millis(if self.options.refresh.is_some() { 15 } else { 200 });
                let until = Instant::now() + calm;
                while let Some(left) = until.checked_duration_since(Instant::now()) {
                    match rx.recv_timeout(left) {
                        Ok(Request::Changed(_)) => {}
                        Ok(other) => {
                            self.handle(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
            }
            for r in first.into_iter().chain(rx.try_iter().collect::<Vec<_>>()) {
                self.handle(r);
            }
            self.publish()?;
        }
    }

    fn handle(&mut self, r: Request) {
        match r {
            Request::Configure(o) => {
                self.no_mixer &= o.mixer == self.options.mixer;
                self.options = o;
            }
            Request::Changed(_) => {}
            Request::SystemVolume(v) => {
                if let Err(e) = mixer::set(self.options.mixer, v) {
                    log::warn!("cannot set the system volume: {e}");
                }
            }
            Request::Command { session, command } => {
                let Some(t) = self.tracked.iter().find(|t| t.id == session) else { return };
                if let Err(e) = self.command(t, &command) {
                    log::warn!("{} failed at {command:?}: {e}", t.name);
                }
            }
        }
    }

    /// Reads everything and reports it. Fails only if the bus is gone.
    fn publish(&mut self) -> zbus::Result<()> {
        match self.sessions() {
            Ok(list) => (self.sink)(Signal::Media(Event::Sessions(list))),
            Err(e) if self.bus.is_closed() => return Err(e),
            Err(e) => {
                log::warn!("cannot list media players: {e}");
                (self.sink)(Signal::Media(Event::Failed(e.to_string())));
            }
        }
        // Nobody sees the volume while the flyout is hidden.
        if !self.no_mixer && (self.options.refresh.is_some() || self.system_volume.is_none()) {
            match mixer::get(self.options.mixer) {
                Ok(v) => {
                    if self.system_volume != Some(v) {
                        (self.sink)(Signal::Media(Event::SystemVolume(v)));
                    }
                    self.system_volume = Some(v);
                }
                Err(e) => {
                    log::info!("the system volume is unavailable: {e}");
                    self.no_mixer = true;
                }
            }
        }
        Ok(())
    }

    fn sessions(&mut self) -> zbus::Result<Vec<Session>> {
        let names = DBusProxy::new(&self.bus)?.list_names()?;
        let mut ids: Vec<String> = names.iter().filter_map(|n| n.strip_prefix(PREFIX)).map(str::to_owned).collect();
        if self.options.ignore_proxies {
            ids.retain(|i| i != PROXY);
        }
        ids.sort();
        self.tracked.retain(|t| ids.contains(&t.id));
        let mut out = Vec::new();
        for id in ids {
            let i = match self.tracked.iter().position(|t| t.id == id) {
                Some(i) => i,
                None => {
                    self.tracked.push(self.meet(id));
                    self.tracked.len() - 1
                }
            };
            if self.tracked[i].silent.is_some_and(|s| Instant::now() < s) {
                continue;
            }
            match self.all(&self.tracked[i].id, PLAYER) {
                Ok(p) => {
                    let cover = self.covers.get(&p, &self.options, self.tx);
                    let t = &mut self.tracked[i];
                    t.silent = None;
                    match cover {
                        Cover::Ready(a) => t.art = Some(a),
                        Cover::None => t.art = None,
                        // The old cover stays for the moment this takes.
                        Cover::Loading => {}
                    }
                    let s = report(t, &p);
                    match (s.playing(), t.started) {
                        (true, None) => t.started = Some(Instant::now()),
                        (false, _) => t.started = None,
                        _ => {}
                    }
                    out.push(s);
                }
                Err(e) => {
                    // Players can vanish while being read; leave those out.
                    log::debug!("{} did not answer: {e}", self.tracked[i].name);
                    self.tracked[i].silent = Some(Instant::now() + SULK);
                }
            }
        }
        let newest = self.tracked.iter().filter_map(|t| Some((t.started?, &t.id))).max();
        if let Some((_, id)) = newest {
            out.iter_mut().for_each(|s| s.current = s.id == *id);
        }
        Ok(out)
    }

    fn meet(&self, id: String) -> Tracked {
        let root = self.all(&id, ROOT).unwrap_or_default();
        let name = text(&root, "Identity").filter(|n| !n.is_empty()).unwrap_or_else(|| pretty(&id));
        log::info!("found player {name} ({id})");
        Tracked { id, name, can_raise: flag(&root, "CanRaise"), started: None, art: None, silent: None }
    }

    fn all(&self, id: &str, interface: &str) -> zbus::Result<Properties> {
        let name = format!("{PREFIX}{id}");
        let m = self.bus.call_method(Some(name.as_str()), PATH, Some(PROPERTIES), "GetAll", &interface)?;
        m.body().deserialize()
    }

    fn command(&self, t: &Tracked, c: &Command) -> zbus::Result<()> {
        let name = format!("{PREFIX}{}", t.id);
        let call = |interface: &str, method: &str| {
            self.bus.call_method(Some(name.as_str()), PATH, Some(interface), method, &()).map(drop)
        };
        let set = |property: &str, v: Value<'_>| {
            self.bus.call_method(Some(name.as_str()), PATH, Some(PROPERTIES), "Set", &(PLAYER, property, v)).map(drop)
        };
        match *c {
            Command::PlayPause => {
                // Say exactly what is meant; some players offer only the toggle.
                let playing = text(&self.all(&t.id, PLAYER)?, "PlaybackStatus").as_deref() == Some("Playing");
                call(PLAYER, if playing { "Pause" } else { "Play" }).or_else(|_| call(PLAYER, "PlayPause"))
            }
            Command::Next => call(PLAYER, "Next"),
            Command::Previous => call(PLAYER, "Previous"),
            Command::Seek(to) => {
                let p = self.all(&t.id, PLAYER)?;
                let to = (to * 1e6) as i64;
                let by = to - p.get("Position").and_then(|v| number(v)).unwrap_or(0.0) as i64;
                let seek = || self.bus.call_method(Some(name.as_str()), PATH, Some(PLAYER), "Seek", &by).map(drop);
                match track_id(&metadata(&p)) {
                    Some(track) => self
                        .bus
                        .call_method(Some(name.as_str()), PATH, Some(PLAYER), "SetPosition", &(track, to))
                        .map(drop)
                        .or_else(|_| seek()),
                    None => seek(),
                }
            }
            Command::Shuffle(on) => set("Shuffle", on.into()),
            Command::Repeat(r) => set(
                "LoopStatus",
                match r {
                    Repeat::Off => "None",
                    Repeat::All => "Playlist",
                    Repeat::One => "Track",
                }
                .into(),
            ),
            Command::Volume(v) => set("Volume", f64::from(v).into()),
            Command::Open if t.can_raise => call(ROOT, "Raise"),
            Command::Open => {
                log::info!("{} cannot show its window on request", t.name);
                Ok(())
            }
        }
    }
}

/// Turns a player's properties into a session.
fn report(t: &Tracked, p: &Properties) -> Session {
    let meta = metadata(p);
    let mut s = Session::new(&t.id, &t.name);
    s.art = t.art.clone();
    s.track = Track {
        title: words(&meta, "xesam:title").or_else(|| words(&meta, "xesam:url").map(|u| title_from(&u))).unwrap_or_default(),
        artist: words(&meta, "xesam:artist").or_else(|| words(&meta, "xesam:albumArtist")).unwrap_or_default(),
        album: words(&meta, "xesam:album").unwrap_or_default(),
    };
    s.playback = match text(p, "PlaybackStatus").as_deref() {
        Some("Playing") => Playback::Playing,
        Some("Paused") => Playback::Paused,
        _ => Playback::Stopped,
    };
    let seconds = |v: Option<&Value<'_>>| v.and_then(number).map_or(0.0, |n| (n / 1e6).max(0.0));
    s.duration = seconds(meta.get("mpris:length").copied());
    // Live streams report the largest number there is.
    if s.duration > 1e8 {
        s.duration = 0.0;
    }
    s.position = seconds(p.get("Position").map(|v| &**v));
    s.rate = p.get("Rate").and_then(|v| number(v)).filter(|r| *r > 0.0).unwrap_or(1.0);
    s.shuffle = flag(p, "Shuffle");
    s.repeat = match text(p, "LoopStatus").as_deref() {
        Some("Playlist") => Repeat::All,
        Some("Track") => Repeat::One,
        _ => Repeat::Off,
    };
    s.volume = p.get("Volume").and_then(|v| number(v)).map(|v| v.clamp(0.0, 1.0) as f32);
    // Absent only in players that do not follow the specification.
    let control = !matches!(p.get("CanControl").map(|v| &**v), Some(Value::Bool(false)));
    let can = |k| control && flag(p, k);
    s.caps = Caps {
        play_pause: if s.playing() { can("CanPause") } else { can("CanPlay") },
        next: can("CanGoNext"),
        previous: can("CanGoPrevious"),
        seek: can("CanSeek") && s.duration > 0.0,
        shuffle: control && p.contains_key("Shuffle"),
        repeat: control && p.contains_key("LoopStatus"),
        volume: control && s.volume.is_some(),
    };
    s
}

/// The track description, with any extra variant wrapping removed.
fn metadata(p: &Properties) -> HashMap<&str, &Value<'static>> {
    let mut out = HashMap::new();
    if let Some(Value::Dict(d)) = p.get("Metadata").map(|v| &**v) {
        for (k, v) in d.iter() {
            if let Value::Str(k) = k {
                out.insert(k.as_str(), inner(v));
            }
        }
    }
    out
}

fn inner<'a, 'v>(v: &'a Value<'v>) -> &'a Value<'v> {
    match v {
        Value::Value(x) => inner(x),
        other => other,
    }
}

fn flag(p: &Properties, key: &str) -> bool {
    matches!(p.get(key).map(|v| &**v), Some(Value::Bool(true)))
}

fn text(p: &Properties, key: &str) -> Option<String> {
    match &**p.get(key)? {
        Value::Str(s) => Some(s.to_string()),
        _ => None,
    }
}

/// Text or a list of texts; players disagree about which to send.
fn words(meta: &HashMap<&str, &Value<'_>>, key: &str) -> Option<String> {
    let s = match meta.get(key)? {
        Value::Str(s) => s.trim().to_owned(),
        Value::Array(a) => {
            let parts: Vec<&str> = a
                .iter()
                .filter_map(|v| match inner(v) {
                    Value::Str(s) => Some(s.trim()),
                    _ => None,
                })
                .filter(|s| !s.is_empty())
                .collect();
            parts.join(", ")
        }
        _ => return None,
    };
    (!s.is_empty()).then_some(s)
}

/// Any numeric type; the specification's i64 is far from universal.
fn number(v: &Value<'_>) -> Option<f64> {
    Some(match *inner(v) {
        Value::I64(n) => n as f64,
        Value::U64(n) => n as f64,
        Value::F64(n) if n.is_finite() => n,
        Value::I32(n) => n.into(),
        Value::U32(n) => n.into(),
        _ => return None,
    })
}

fn track_id(meta: &HashMap<&str, &Value<'_>>) -> Option<ObjectPath<'static>> {
    let s = match meta.get("mpris:trackid")? {
        Value::ObjectPath(p) => p.as_str(),
        Value::Str(s) => s.as_str(),
        _ => return None,
    };
    if s.ends_with("/NoTrack") {
        return None;
    }
    ObjectPath::try_from(s.to_owned()).ok()
}

/// The file name at the end of an address, without its extension.
fn title_from(url: &str) -> String {
    let name = match file_path(url) {
        Some(p) => p.file_stem().map(|n| n.to_string_lossy().into_owned()),
        None => url.split(['?', '#']).next().and_then(|u| u.trim_end_matches('/').rsplit('/').next()).map(str::to_owned),
    };
    name.unwrap_or_default()
}

/// Makes `firefox.instance_1_23` presentable.
fn pretty(id: &str) -> String {
    let mut c = id.split('.').next().unwrap_or(id).chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => "Media player".into(),
    }
}

enum Cover {
    None,
    Loading,
    Ready(Arc<Art>),
}

enum Entry {
    Loading(Instant),
    Ready(Arc<Art>),
    Failed(Instant),
}

/// An address and, for files, when they were last written: some players keep
/// reusing one file name.
type Key = (String, Option<SystemTime>);

/// The last few covers. Loading them happens on threads of their own.
#[derive(Default)]
struct Covers(Arc<Mutex<Vec<(Key, Entry)>>>);

impl Covers {
    const KEEP: usize = 8;

    fn get(&self, p: &Properties, o: &Options, tx: &mpsc::Sender<Request>) -> Cover {
        let Some(url) = words(&metadata(p), "mpris:artUrl") else { return Cover::None };
        let remote = url.starts_with("https://") || url.starts_with("http://");
        if remote && !o.remote_artwork {
            return Cover::None;
        }
        let written = file_path(&url).and_then(|f| f.metadata().ok()?.modified().ok());
        let key = (url, written);
        let mut list = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, e)) = list.iter().find(|(k, _)| *k == key) {
            match e {
                Entry::Ready(a) => return Cover::Ready(a.clone()),
                // A slow connection must not leave the wrong cover up for long.
                Entry::Loading(since) if since.elapsed() < Duration::from_secs(2) => return Cover::Loading,
                Entry::Loading(_) => return Cover::None,
                // Files often appear a moment after they are announced.
                Entry::Failed(at) if at.elapsed() < Duration::from_secs(if remote { 30 } else { 1 }) => return Cover::None,
                Entry::Failed(_) => list.retain(|(k, _)| *k != key),
            }
        }
        if list.len() >= Self::KEEP {
            list.remove(0);
        }
        list.push((key.clone(), Entry::Loading(Instant::now())));
        drop(list);
        let (shared, tx) = (self.0.clone(), tx.clone());
        let body = move || {
            let entry = match load(&key.0).and_then(|b| Art::decode(&b).map_err(|e| e.to_string())) {
                Ok(a) => Entry::Ready(Arc::new(a)),
                Err(e) => {
                    log::debug!("cannot load a cover: {e}");
                    Entry::Failed(Instant::now())
                }
            };
            let mut list = shared.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, e)) = list.iter_mut().find(|(k, _)| *k == key) {
                *e = entry;
            }
            drop(list);
            let _ = tx.send(Request::Changed(None));
        };
        if let Err(e) = std::thread::Builder::new().name("cover".into()).spawn(body) {
            log::warn!("cannot load covers: {e}");
            return Cover::None;
        }
        Cover::Loading
    }
}

fn load(url: &str) -> Result<Vec<u8>, String> {
    if let Some(path) = file_path(url) {
        let size = path.metadata().map_err(|e| e.to_string())?.len();
        if size > MAX_COVER {
            return Err(format!("{} is too large", path.display()));
        }
        return std::fs::read(path).map_err(|e| e.to_string());
    }
    if let Some(data) = url.strip_prefix("data:") {
        let (kind, body) = data.split_once(',').ok_or("malformed data address")?;
        return if kind.ends_with(";base64") { base64(body) } else { Err("unsupported data address".into()) };
    }
    // Spotify announces addresses on a host that no longer serves them.
    let url = url.replacen("https://open.spotify.com/image/", "https://i.scdn.co/image/", 1);
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(format!("unsupported address {url}"));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).build().into();
    let mut answer = agent.get(&url).call().map_err(|e| e.to_string())?;
    answer.body_mut().with_config().limit(MAX_COVER).read_to_vec().map_err(|e| e.to_string())
}

fn base64(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut bits, mut n) = (0u32, 0);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err("invalid base64".into()),
        };
        bits = bits << 6 | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_titles_are_presentable() {
        assert_eq!(pretty("firefox.instance_1_23"), "Firefox");
        assert_eq!(title_from("file:///music/My%20Song.flac"), "My Song");
        assert_eq!(title_from("https://radio.example/live/?x=1"), "live");
    }

    #[test]
    fn embedded_covers_decode() {
        assert_eq!(base64("SGVsbG8h").unwrap(), b"Hello!");
        assert_eq!(base64("SGVsbG8=").unwrap(), b"Hello");
        assert!(base64("a*b").is_err());
    }

    #[test]
    fn odd_types_are_accepted() {
        assert_eq!(number(&Value::U64(5)), Some(5.0));
        assert_eq!(number(&Value::Value(Box::new(Value::F64(2.5)))), Some(2.5));
        assert_eq!(number(&Value::F64(f64::NAN)), None);
        let artists = Value::from(vec!["A", " ", "B"]);
        let meta = HashMap::from([("a", &artists)]);
        assert_eq!(words(&meta, "a").as_deref(), Some("A, B"));
    }
}
