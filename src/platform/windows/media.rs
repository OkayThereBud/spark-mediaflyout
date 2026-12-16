//! Media sessions from Windows' system media transport controls (GSMTC), the
//! same source the volume flyout and lock screen use.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, mpsc},
    time::{Duration, Instant, SystemTime},
};

use windows::{
    Foundation::TypedEventHandler,
    Media::{
        Control::{
            GlobalSystemMediaTransportControlsSession as Gsmtc, GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        MediaPlaybackAutoRepeatMode as AutoRepeat,
    },
    Storage::Streams::DataReader,
    Win32::{
        Foundation::{E_FAIL, HWND, LPARAM},
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree},
        UI::{
            Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY},
            WindowsAndMessaging::{
                EnumWindows, GW_OWNER, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
                SW_RESTORE, SetForegroundWindow, ShowWindow,
            },
        },
    },
    core::{BOOL, HSTRING, Result, RuntimeType},
};
use windows_future::IAsyncOperation;

use super::audio::{self, Process};
use crate::{
    media::{Art, Caps, Command, Event, Options, Playback, Repeat, Request, Session, Track},
    platform::{Signal, Sink},
};

/// A player that does not answer must not hold up the others.
const PATIENCE: Duration = Duration::from_secs(2);
const TICKS: f64 = 1e7;
/// Seconds between the Windows and Unix epochs.
const EPOCH: f64 = 11_644_473_600.0;

/// Starts the backend thread. Requests go in, events come out of `sink`.
pub fn start(options: Options, sink: Sink) -> mpsc::Sender<Request> {
    let (tx, rx) = mpsc::channel();
    let own = tx.clone();
    let body = move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut retry = Duration::from_secs(1);
        let mut options = options;
        loop {
            match Backend::new(options.clone(), &sink, &own) {
                Ok(mut b) => return b.run(&rx),
                Err(e) => {
                    log::warn!("media sessions are unavailable: {e}");
                    let text = format!("Windows media controls are unavailable: {}", e.message());
                    sink(Signal::Media(Event::Failed(text)));
                }
            }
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

/// Waits for an asynchronous call, but not forever.
fn wait<T: RuntimeType + 'static>(op: &IAsyncOperation<T>) -> Result<T> {
    let (tx, rx) = mpsc::channel();
    op.when(move |_| {
        let _ = tx.send(());
    })?;
    match rx.recv_timeout(PATIENCE) {
        Ok(()) => op.GetResults(),
        Err(_) => Err(windows::core::Error::new(E_FAIL, "no answer from the player")),
    }
}

/// A session we listen to, with what we keep between reports.
struct Tracked {
    session: Gsmtc,
    id: String,
    app_id: String,
    name: String,
    tokens: [i64; 3],
    track: Track,
    art: Option<Arc<Art>>,
    /// Hash of the encoded cover, to avoid decoding the same one again.
    art_hash: u64,
    /// Track and cover need to be read again.
    stale: bool,
}

impl Drop for Tracked {
    fn drop(&mut self) {
        let [a, b, c] = self.tokens;
        // The player may already be gone, taking the registrations with it.
        let _ = self.session.RemoveMediaPropertiesChanged(a);
        let _ = self.session.RemovePlaybackInfoChanged(b);
        let _ = self.session.RemoveTimelinePropertiesChanged(c);
    }
}

struct Backend<'a> {
    manager: Manager,
    options: Options,
    sink: &'a Sink,
    tx: &'a mpsc::Sender<Request>,
    tracked: Vec<Tracked>,
    /// Display names by app id; looking them up is slow.
    names: HashMap<String, String>,
    system_volume: Option<f32>,
}

impl<'a> Backend<'a> {
    fn new(options: Options, sink: &'a Sink, tx: &'a mpsc::Sender<Request>) -> Result<Self> {
        let manager = wait(&Manager::RequestAsync()?)?;
        let t = tx.clone();
        manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Request::Changed(None));
            Ok(())
        }))?;
        let t = tx.clone();
        manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Request::Changed(None));
            Ok(())
        }))?;
        Ok(Self { manager, options, sink, tx, tracked: Vec::new(), names: HashMap::new(), system_volume: None })
    }

    fn run(&mut self, rx: &mpsc::Receiver<Request>) {
        self.publish();
        loop {
            // Without a refresh interval this sleeps until something happens.
            let first = match self.options.refresh {
                Some(d) => match rx.recv_timeout(d) {
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    other => other.ok(),
                },
                None => match rx.recv() {
                    Ok(r) => Some(r),
                    Err(_) => return,
                },
            };
            // Players announce a new track as a burst of small changes.
            if matches!(first, Some(Request::Changed(_))) {
                std::thread::sleep(Duration::from_millis(15));
            }
            for r in first.into_iter().chain(rx.try_iter().collect::<Vec<_>>()) {
                self.handle(r);
            }
            self.publish();
        }
    }

    fn handle(&mut self, r: Request) {
        match r {
            Request::Configure(o) => {
                if o.crop_spotify != self.options.crop_spotify {
                    for t in &mut self.tracked {
                        t.stale = true;
                        t.art_hash = 0;
                    }
                }
                self.options = o;
            }
            Request::Changed(Some(id)) => {
                if let Some(t) = self.tracked.iter_mut().find(|t| t.id == id) {
                    t.stale = true;
                }
            }
            Request::Changed(None) => {}
            Request::SystemVolume(v) => {
                if let Err(e) = audio::set_system(v) {
                    log::warn!("cannot set the system volume: {e}");
                }
            }
            Request::Command { session, command } => {
                let Some(t) = self.tracked.iter().find(|t| t.id == session) else { return };
                match t.command(&command) {
                    Ok(true) => {}
                    Ok(false) => log::info!("{} refused {command:?}", t.name),
                    Err(e) => log::warn!("{} failed at {command:?}: {e}", t.name),
                }
            }
        }
    }

    /// Reads everything and reports it.
    fn publish(&mut self) {
        match self.sessions() {
            Ok(list) => (self.sink)(Signal::Media(Event::Sessions(list))),
            Err(e) => {
                log::warn!("cannot list media sessions: {e}");
                (self.sink)(Signal::Media(Event::Failed(e.message())));
            }
        }
        // Nobody sees the volume while the flyout is hidden.
        if self.options.refresh.is_some() || self.system_volume.is_none() {
            let now = audio::system().ok();
            if let Some(v) = now.filter(|_| now != self.system_volume) {
                (self.sink)(Signal::Media(Event::SystemVolume(v)));
            }
            self.system_volume = now;
        }
    }

    fn sessions(&mut self) -> Result<Vec<Session>> {
        let mut found: Vec<(String, String, Gsmtc)> = Vec::new();
        for s in self.manager.GetSessions()? {
            let app_id = s.SourceAppUserModelId()?.to_string();
            // Some apps open several sessions under one id.
            let n = found.iter().filter(|(a, ..)| *a == app_id).count();
            let id = if n == 0 { app_id.clone() } else { format!("{app_id}#{n}") };
            found.push((app_id, id, s));
        }
        self.tracked.retain(|t| found.iter().any(|(_, id, s)| *id == t.id && *s == t.session));
        let current = self.manager.GetCurrentSession().ok();
        let mut out = Vec::new();
        for (app_id, id, s) in found {
            if !self.tracked.iter().any(|t| t.id == id) {
                let name = self.names.entry(app_id.clone()).or_insert_with(|| display_name(&app_id)).clone();
                log::info!("found player {name} ({app_id})");
                self.tracked.push(Tracked::new(s.clone(), id.clone(), app_id, name, self.tx)?);
            }
            let Some(t) = self.tracked.iter_mut().find(|t| t.id == id) else { continue };
            if t.stale {
                t.stale = false;
                if let Err(e) = t.read_track(self.options.crop_spotify) {
                    log::debug!("{} has no track information: {e}", t.name);
                }
            }
            let is_current = current.as_ref() == Some(&s);
            // Sessions can vanish while being read; leave those out.
            match t.report(is_current) {
                Ok(s) => out.push(s),
                Err(e) => log::debug!("{} went away: {e}", t.name),
            }
        }
        Ok(out)
    }
}

impl Tracked {
    fn new(session: Gsmtc, id: String, app_id: String, name: String, tx: &mpsc::Sender<Request>) -> Result<Self> {
        let (t, i) = (tx.clone(), id.clone());
        let a = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Request::Changed(Some(i.clone())));
            Ok(())
        }))?;
        let t = tx.clone();
        let b = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Request::Changed(None));
            Ok(())
        }))?;
        let t = tx.clone();
        let c = session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Request::Changed(None));
            Ok(())
        }))?;
        Ok(Self { session, id, app_id, name, tokens: [a, b, c], track: Track::default(), art: None, art_hash: 0, stale: true })
    }

    fn read_track(&mut self, crop_spotify: bool) -> Result<()> {
        let p = wait(&self.session.TryGetMediaPropertiesAsync()?)?;
        let text = |r: Result<HSTRING>| r.map(|s| s.to_string().trim().to_owned()).unwrap_or_default();
        let mut artist = text(p.Artist());
        if artist.is_empty() {
            artist = text(p.AlbumArtist());
        }
        let track = Track { title: text(p.Title()), artist, album: text(p.AlbumTitle()) };
        let changed = track != self.track;
        self.track = track;

        let bytes = p.Thumbnail().and_then(|t| {
            let stream = wait(&t.OpenReadAsync()?)?;
            let size = u32::try_from(stream.Size()?).unwrap_or(0).min(32 << 20);
            let reader = DataReader::CreateDataReader(&stream)?;
            let n = reader.LoadAsync(size)?.join()?;
            let mut bytes = vec![0; n as usize];
            reader.ReadBytes(&mut bytes)?;
            Ok(bytes)
        });
        match bytes {
            Ok(bytes) if !bytes.is_empty() => {
                let mut h = DefaultHasher::new();
                bytes.hash(&mut h);
                let hash = h.finish();
                if hash != self.art_hash {
                    self.art_hash = hash;
                    let spotify = crop_spotify && self.app_id.to_lowercase().contains("spotify");
                    let art = if spotify { Art::decode_spotify(&bytes) } else { Art::decode(&bytes) };
                    if let Err(e) = &art {
                        log::warn!("{} sent an unreadable cover: {e}", self.name);
                    }
                    self.art = art.ok().map(Arc::new);
                }
            }
            // Often the cover follows a moment after the title. Keep the old
            // one only if it still belongs to this track.
            _ if changed => {
                self.art = None;
                self.art_hash = 0;
            }
            _ => {}
        }
        Ok(())
    }

    fn report(&self, current: bool) -> Result<Session> {
        let info = self.session.GetPlaybackInfo()?;
        let can = info.Controls()?;
        let line = self.session.GetTimelineProperties()?;
        let mut s = Session::new(&self.id, &self.name);
        s.track = self.track.clone();
        s.art = self.art.clone();
        s.current = current;
        s.playback = match info.PlaybackStatus()? {
            Status::Playing => Playback::Playing,
            Status::Paused => Playback::Paused,
            Status::Changing | Status::Opened => Playback::Loading,
            _ => Playback::Stopped,
        };
        s.shuffle = info.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false);
        s.repeat = match info.AutoRepeatMode().and_then(|v| v.Value()) {
            Ok(AutoRepeat::Track) => Repeat::One,
            Ok(AutoRepeat::List) => Repeat::All,
            _ => Repeat::Off,
        };
        s.rate = info.PlaybackRate().and_then(|v| v.Value()).ok().filter(|r| *r > 0.0).unwrap_or(1.0);

        let start = line.StartTime()?.Duration as f64 / TICKS;
        s.duration = (line.EndTime()?.Duration as f64 / TICKS - start).max(0.0);
        s.position = (line.Position()?.Duration as f64 / TICKS - start).max(0.0);
        // The position is as old as the player's last update.
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs_f64();
        let age = now - (line.LastUpdatedTime()?.UniversalTime as f64 / TICKS - EPOCH);
        // Players that never fill it in would otherwise be centuries ahead.
        if (0.0..86_400.0).contains(&age) {
            let stamp = Instant::now().checked_sub(Duration::from_secs_f64(age));
            s.stamp = stamp.unwrap_or_else(Instant::now);
        }

        s.caps = Caps {
            play_pause: can.IsPlayPauseToggleEnabled()? || can.IsPlayEnabled()? || can.IsPauseEnabled()?,
            next: can.IsNextEnabled()?,
            previous: can.IsPreviousEnabled()?,
            seek: can.IsPlaybackPositionEnabled()? && s.duration > 0.0,
            shuffle: can.IsShuffleEnabled()?,
            repeat: can.IsRepeatEnabled()?,
            volume: false,
        };
        Ok(s)
    }

    /// Carries out `c`. `Ok(false)` means the player declined.
    fn command(&self, c: &Command) -> Result<bool> {
        let s = &self.session;
        match *c {
            Command::PlayPause => {
                // Say exactly what is meant; some players offer only the toggle.
                let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
                let direct = if playing { s.TryPauseAsync()? } else { s.TryPlayAsync()? };
                Ok(wait(&direct)? || wait(&s.TryTogglePlayPauseAsync()?)?)
            }
            Command::Next => wait(&s.TrySkipNextAsync()?),
            Command::Previous => wait(&s.TrySkipPreviousAsync()?),
            Command::Seek(to) => {
                let start = s.GetTimelineProperties()?.StartTime()?.Duration;
                wait(&s.TryChangePlaybackPositionAsync(start + (to * TICKS) as i64)?)
            }
            Command::Shuffle(on) => wait(&s.TryChangeShuffleActiveAsync(on)?),
            Command::Repeat(r) => wait(&s.TryChangeAutoRepeatModeAsync(match r {
                Repeat::Off => AutoRepeat::None,
                Repeat::All => AutoRepeat::List,
                Repeat::One => AutoRepeat::Track,
            })?),
            Command::Volume(_) => Ok(false),
            Command::Open => Ok(bring_forward(&self.app_id, &self.name) || launch(&self.app_id)),
        }
    }
}

/// The name the Start menu shows for an app id.
fn display_name(app_id: &str) -> String {
    let lookup = || -> Result<String> {
        unsafe {
            let path = HSTRING::from(format!("shell:AppsFolder\\{app_id}"));
            let item: IShellItem = SHCreateItemFromParsingName(&path, None)?;
            let text = item.GetDisplayName(SIGDN_NORMALDISPLAY)?;
            let name = text.to_string();
            CoTaskMemFree(Some(text.0.cast()));
            Ok(name?)
        }
    };
    lookup().ok().filter(|n| !n.is_empty()).unwrap_or_else(|| pretty(app_id))
}

/// Makes `Vendor.Some.Player_hash!App` or `player.exe` presentable.
fn pretty(app_id: &str) -> String {
    let file = app_id.rsplit(['\\', '/']).next().unwrap_or(app_id);
    let base = match file.to_ascii_lowercase().strip_suffix(".exe") {
        Some(stem) => &file[..stem.len()],
        None => file.split(['_', '!']).next().and_then(|f| f.rsplit('.').next()).unwrap_or(file),
    };
    let mut c = base.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => "Media player".into(),
    }
}

/// Raises the player's main window, if it has one.
fn bring_forward(app_id: &str, name: &str) -> bool {
    struct Search<'a> {
        app_id: &'a str,
        name: &'a str,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(w: HWND, p: LPARAM) -> BOOL {
        unsafe {
            let s = &mut *(p.0 as *mut Search<'_>);
            let owned = GetWindow(w, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            if !owned && IsWindowVisible(w).as_bool() && GetWindowTextLengthW(w) > 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(w, Some(&mut pid));
                if Process::of(pid).is_some_and(|x| x.belongs_to(s.app_id, s.name)) {
                    s.found = Some(w);
                    return false.into();
                }
            }
            true.into()
        }
    }
    let mut s = Search { app_id, name, found: None };
    unsafe {
        // Reports an error when the search is ended early.
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut s as isize));
        let Some(w) = s.found else { return false };
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        SetForegroundWindow(w).as_bool()
    }
}

/// Starts the app, which makes running ones show themselves.
fn launch(app_id: &str) -> bool {
    super::open(&format!("shell:AppsFolder\\{app_id}")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::pretty;

    #[test]
    fn app_ids_become_names() {
        assert_eq!(pretty("foobar2000.exe"), "Foobar2000");
        assert_eq!(pretty("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "ZuneMusic");
        assert_eq!(pretty("C:\\Apps\\mpv.EXE"), "Mpv");
        assert_eq!(pretty(""), "Media player");
    }
}
