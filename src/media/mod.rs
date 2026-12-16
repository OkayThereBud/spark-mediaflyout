//! Media sessions, independent of where they come from.
//!
//! A platform backend (GSMTC on Windows, MPRIS on Linux) runs on its own
//! thread, pushes complete session lists as [`Event`]s and receives
//! [`Request`]s. [`Player`] picks the session to show, applies commands
//! optimistically so the UI never waits for a round trip, and falls back to
//! the demo player.

pub mod art;
pub mod covers;
pub mod demo;
pub mod watch;

use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use crate::config::{Config, DemoMode, SessionPolicy, VolumeTarget};
pub use art::{Art, Palette};
use demo::Demo;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Playback {
    Playing,
    Paused,
    /// The player is switching tracks or buffering.
    Loading,
    #[default]
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn next(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

/// What a player lets us do. Unsupported controls are shown disabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Caps {
    pub play_pause: bool,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
    pub shuffle: bool,
    pub repeat: bool,
    pub volume: bool,
}

/// One media player.
#[derive(Clone, Debug)]
pub struct Session {
    /// Stable identity used to address commands.
    pub id: String,
    /// Human-readable player name.
    pub app: String,
    pub track: Track,
    pub playback: Playback,
    /// Position in seconds at `stamp`.
    pub position: f64,
    pub stamp: Instant,
    pub duration: f64,
    pub rate: f64,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// 0..=1 if the player's volume is known.
    pub volume: Option<f32>,
    pub caps: Caps,
    pub art: Option<Arc<Art>>,
    /// The session the OS considers current.
    pub current: bool,
}

impl Session {
    pub fn new(id: impl Into<String>, app: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            app: app.into(),
            track: Track::default(),
            playback: Playback::Stopped,
            position: 0.0,
            stamp: Instant::now(),
            duration: 0.0,
            rate: 1.0,
            shuffle: false,
            repeat: Repeat::Off,
            volume: None,
            caps: Caps::default(),
            art: None,
            current: false,
        }
    }

    pub fn playing(&self) -> bool {
        self.playback == Playback::Playing
    }

    /// Position now, extrapolated from the last report.
    pub fn now(&self) -> f64 {
        let moved = if self.playing() { self.stamp.elapsed().as_secs_f64() * self.rate } else { 0.0 };
        let p = (self.position + moved).max(0.0);
        if self.duration > 0.0 { p.min(self.duration) } else { p }
    }

    pub fn progress(&self) -> f32 {
        if self.duration > 0.0 { (self.now() / self.duration) as f32 } else { 0.0 }
    }

    /// Whether this report shows a seek to `to`, sent `ago`, as done.
    fn landed(&self, to: f64, ago: Duration) -> bool {
        let moved = if self.playing() { ago.as_secs_f64() * self.rate } else { 0.0 };
        (self.now() - (to + moved)).abs() <= SEEK_NEAR
    }

    /// Case-insensitive match on the name or id, as used by the settings.
    pub fn matches(&self, name: &str) -> bool {
        let name = name.trim().to_lowercase();
        !name.is_empty() && (self.app.to_lowercase().contains(&name) || self.id.to_lowercase().contains(&name))
    }

    /// Updates local state as if the player had already obeyed.
    pub fn apply(&mut self, c: &Command) {
        match *c {
            Command::PlayPause => {
                self.position = self.now();
                self.stamp = Instant::now();
                self.playback = if self.playing() { Playback::Paused } else { Playback::Playing };
            }
            Command::Seek(to) => {
                self.position = to;
                self.stamp = Instant::now();
            }
            Command::Shuffle(on) => self.shuffle = on,
            Command::Repeat(r) => self.repeat = r,
            Command::Volume(v) => self.volume = Some(v),
            Command::Next | Command::Previous | Command::Open => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    /// Absolute position in seconds.
    Seek(f64),
    Shuffle(bool),
    Repeat(Repeat),
    Volume(f32),
    /// Bring the player's own window forward.
    Open,
}

/// Messages to a backend thread.
#[derive(Debug)]
pub enum Request {
    Command {
        session: String,
        command: Command,
    },
    SystemVolume(f32),
    Configure(Options),
    /// Sent by a backend's own listeners: a player reported a change. With an
    /// id, that player's track or cover may be different.
    Changed(Option<String>),
}

/// The settings a backend needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// How often to poll positions; `None` while the flyout is hidden.
    pub refresh: Option<Duration>,
    pub crop_spotify: bool,
    pub ignore_proxies: bool,
    pub remote_artwork: bool,
    pub mixer: crate::config::LinuxMixer,
}

impl Options {
    pub fn new(cfg: &Config, visible: bool) -> Self {
        Self {
            refresh: visible.then(|| Duration::from_millis(cfg.media.refresh as u64)),
            crop_spotify: cfg.windows.crop_spotify_artwork,
            ignore_proxies: cfg.linux.ignore_proxies,
            remote_artwork: cfg.linux.remote_artwork,
            mixer: cfg.linux.mixer,
        }
    }
}

/// Messages from a backend thread.
#[derive(Clone, Debug)]
pub enum Event {
    Sessions(Vec<Session>),
    SystemVolume(f32),
    /// The media service is unreachable. The backend keeps retrying.
    Failed(String),
}

/// What the flyout should present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status<'a> {
    /// Waiting for the first answer from the system.
    Loading,
    Ready,
    /// No player is open.
    Idle,
    Failed(&'a str),
}

/// How long a local change outranks reports that may predate it.
const HOLD: Duration = Duration::from_millis(900);
/// A seek is held until the player reports a position near it, or this long.
/// Some players take a second or two, and report the old position meanwhile.
const SEEK_HOLD: Duration = Duration::from_secs(5);
/// How close a reported position must be to count as the seek arriving.
const SEEK_NEAR: f64 = 1.5;

pub struct Player {
    sessions: Vec<Session>,
    system_volume: Option<f32>,
    failure: Option<String>,
    heard: bool,
    demo: Demo,
    /// Chosen by hand in the flyout; outranks the policy while it exists.
    chosen: Option<String>,
    /// The player that fell silent last. It stays on display while none plays.
    last: Option<String>,
    /// Commands the player may not have reported back yet.
    pending: Vec<(Instant, String, Command)>,
    /// Volume to return to after muting.
    unmute: f32,
    tx: Option<mpsc::Sender<Request>>,
    cfg: Config,
}

impl Player {
    /// `tx` leads to the platform backend; without one only the demo works.
    pub fn new(cfg: &Config, tx: Option<mpsc::Sender<Request>>) -> Self {
        Self {
            sessions: Vec::new(),
            system_volume: None,
            failure: None,
            heard: tx.is_none(),
            demo: Demo::default(),
            chosen: None,
            last: None,
            pending: Vec::new(),
            unmute: 0.5,
            tx,
            cfg: cfg.clone(),
        }
    }

    pub fn configure(&mut self, cfg: &Config) {
        self.cfg = cfg.clone();
    }

    pub fn request(&self, r: Request) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(r);
        }
    }

    pub fn on_event(&mut self, e: Event) {
        match e {
            Event::Sessions(mut list) => {
                self.heard = true;
                self.failure = None;
                // A seek is done once the player reports a position near it.
                self.pending.retain(|(t, id, c)| match c {
                    Command::Seek(to) => {
                        let arrived = list.iter().any(|s| s.id == *id && s.landed(*to, t.elapsed()));
                        !arrived && t.elapsed() < SEEK_HOLD
                    }
                    _ => t.elapsed() < HOLD,
                });
                for s in &mut list {
                    if let Some(old) = self.sessions.iter().find(|o| o.id == s.id) {
                        for (_, _, c) in self.pending.iter().filter(|(_, id, _)| *id == old.id) {
                            match c {
                                // Toggling twice would undo it, so copy the outcome.
                                Command::PlayPause => {
                                    s.playback = old.playback;
                                    s.position = old.position;
                                    s.stamp = old.stamp;
                                }
                                Command::Seek(_) => {
                                    s.position = old.position;
                                    s.stamp = old.stamp;
                                }
                                other => s.apply(other),
                            }
                        }
                    }
                }
                // Several may stop in one report; the one on display counts.
                let silent = |id: &String| list.iter().any(|s| s.id == *id && !s.playing());
                let shown = self.pick().filter(|s| s.playing()).map(|s| s.id.clone());
                if let Some(id) = shown.filter(silent) {
                    self.last = Some(id);
                } else if let Some(s) = self.sessions.iter().find(|s| s.playing() && silent(&s.id)) {
                    self.last = Some(s.id.clone());
                }
                self.sessions = list;
                if self.chosen.as_ref().is_some_and(|c| !self.sessions.iter().any(|s| s.id == *c)) {
                    self.chosen = None;
                }
            }
            Event::SystemVolume(v) => {
                let held = self.pending.iter().any(|(t, id, _)| id.is_empty() && t.elapsed() < HOLD);
                if !held {
                    self.system_volume = Some(v);
                }
            }
            Event::Failed(e) => {
                self.heard = true;
                self.failure = Some(e);
                self.sessions.clear();
            }
        }
    }

    /// Real sessions that are not ignored.
    pub fn sessions(&self) -> impl Iterator<Item = &Session> {
        self.sessions.iter().filter(|s| !self.cfg.media.ignored.iter().any(|i| s.matches(i)))
    }

    fn pick(&self) -> Option<&Session> {
        let m = &self.cfg.media;
        if let Some(s) = self.chosen.as_ref().and_then(|c| self.sessions().find(|s| s.id == *c)) {
            return Some(s);
        }
        if let Some(s) = self.sessions().find(|s| s.matches(&m.preferred_player)) {
            return Some(s);
        }
        match m.session {
            SessionPolicy::Preferred if !m.preferred_player.is_empty() => None,
            SessionPolicy::System => self.sessions().find(|s| s.current).or_else(|| self.sessions().next()),
            _ => self.sessions().min_by_key(|s| {
                let rank = m.priority.iter().position(|p| s.matches(p)).unwrap_or(usize::MAX);
                let waiting = !s.playing() && self.last.as_ref() != Some(&s.id);
                (!s.playing(), waiting, rank, !s.current)
            }),
        }
    }

    pub fn is_demo(&self) -> bool {
        match self.cfg.media.demo {
            DemoMode::Always => true,
            DemoMode::Never => false,
            DemoMode::Auto => self.heard && self.pick().is_none(),
        }
    }

    /// The session on display.
    pub fn current(&self) -> Option<&Session> {
        if self.is_demo() { Some(self.demo.session()) } else { self.pick() }
    }

    pub fn status(&self) -> Status<'_> {
        if self.current().is_some() {
            Status::Ready
        } else if let Some(e) = &self.failure {
            Status::Failed(e)
        } else if !self.heard {
            Status::Loading
        } else {
            Status::Idle
        }
    }

    /// Advances the demo player. Returns true when its track changed.
    pub fn tick(&mut self) -> bool {
        self.is_demo() && self.demo.tick()
    }

    /// Switches to the next open player.
    pub fn cycle(&mut self) {
        let ids: Vec<_> = self.sessions().map(|s| s.id.clone()).collect();
        if ids.len() < 2 {
            return;
        }
        let at = self.pick().and_then(|s| ids.iter().position(|i| *i == s.id)).unwrap_or(0);
        self.chosen = Some(ids[(at + 1) % ids.len()].clone());
    }

    /// Volume of whatever the volume control is set to control.
    pub fn volume(&self) -> Option<f32> {
        let own = self.current().filter(|s| s.caps.volume).and_then(|s| s.volume);
        if self.is_demo() {
            return own;
        }
        match self.cfg.controls.volume_target {
            VolumeTarget::Player => own.or(self.system_volume),
            VolumeTarget::System => self.system_volume.or(own),
        }
    }

    pub fn set_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        if v > 0.0 {
            self.unmute = v;
        }
        let own = self.current().is_some_and(|s| s.caps.volume);
        let system = self.cfg.controls.volume_target == VolumeTarget::System;
        if own && (self.is_demo() || !system) {
            self.command(Command::Volume(v));
        } else {
            self.system_volume = Some(v);
            self.pending.push((Instant::now(), String::new(), Command::Volume(v)));
            self.request(Request::SystemVolume(v));
        }
    }

    pub fn nudge_volume(&mut self, steps: f32) {
        if let Some(v) = self.volume() {
            self.set_volume(v + steps * self.cfg.controls.volume_step / 100.0);
        }
    }

    pub fn toggle_mute(&mut self) {
        if let Some(v) = self.volume() {
            if v > 0.0 {
                self.unmute = v;
                self.set_volume(0.0);
            } else {
                self.set_volume(self.unmute);
            }
        }
    }

    /// Jumps relative to the current position.
    pub fn skip(&mut self, seconds: f64) {
        if let Some(s) = self.current().filter(|s| s.caps.seek) {
            let end = if s.duration > 0.0 { s.duration } else { f64::MAX };
            let to = (s.now() + seconds).clamp(0.0, end);
            self.command(Command::Seek(to));
        }
    }

    pub fn command(&mut self, c: Command) {
        let c = match c {
            Command::Previous
                if self.cfg.controls.restart_first && self.current().is_some_and(|s| s.caps.seek && s.now() > 3.0) =>
            {
                Command::Seek(0.0)
            }
            c => c,
        };
        if self.is_demo() {
            self.demo.command(&c);
            return;
        }
        let Some(id) = self.pick().map(|s| s.id.clone()) else { return };
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
            let was = s.playing();
            s.apply(&c);
            if was && !s.playing() {
                self.last = Some(id.clone());
            }
        }
        // Only the newest pending command of a kind matters.
        self.pending.retain(|(_, i, p)| *i != id || std::mem::discriminant(p) != std::mem::discriminant(&c));
        if !matches!(c, Command::Next | Command::Previous | Command::Open) {
            self.pending.push((Instant::now(), id.clone(), c.clone()));
        }
        self.request(Request::Command { session: id, command: c });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, playing: bool) -> Session {
        let mut s = Session::new(id, id);
        s.playback = if playing { Playback::Playing } else { Playback::Paused };
        s.duration = 100.0;
        s.caps = Caps { play_pause: true, seek: true, volume: true, ..Default::default() };
        s.volume = Some(0.5);
        s
    }

    fn player(edit: impl FnOnce(&mut Config), list: Vec<Session>) -> (Player, mpsc::Receiver<Request>) {
        let mut cfg = Config::default();
        edit(&mut cfg);
        let (tx, rx) = mpsc::channel();
        let mut p = Player::new(&cfg, Some(tx));
        p.on_event(Event::Sessions(list));
        (p, rx)
    }

    fn shown(p: &Player) -> &str {
        &p.current().unwrap().id
    }

    #[test]
    fn smart_policy_prefers_playing_then_priority() {
        let (p, _rx) = player(|_| {}, vec![session("spotify", false), session("firefox", true)]);
        assert_eq!(shown(&p), "firefox");
        let (p, _rx) = player(|_| {}, vec![session("firefox", true), session("vlc", true), session("spotify", true)]);
        assert_eq!(shown(&p), "spotify");
    }

    #[test]
    fn preferred_ignored_and_system_policies() {
        let list = || vec![session("firefox", true), session("mpv", false)];
        let (p, _rx) = player(|c| c.media.preferred_player = "MPV".into(), list());
        assert_eq!(shown(&p), "mpv");
        let (p, _rx) = player(|c| c.media.ignored = vec!["fire".into()], list());
        assert_eq!(shown(&p), "mpv");
        let mut l = list();
        l[1].current = true;
        let (p, _rx) = player(|c| c.media.session = SessionPolicy::System, l);
        assert_eq!(shown(&p), "mpv");
    }

    #[test]
    fn demo_only_fills_in_when_idle() {
        let (p, _rx) = player(|_| {}, vec![]);
        assert!(p.is_demo());
        let (p, _rx) = player(|_| {}, vec![session("a", false)]);
        assert!(!p.is_demo());
        let (p, _rx) = player(|c| c.media.demo = DemoMode::Never, vec![]);
        assert_eq!(p.status(), Status::Idle);
    }

    #[test]
    fn stale_reports_do_not_undo_a_command() {
        let (mut p, rx) = player(|_| {}, vec![session("a", true)]);
        p.command(Command::PlayPause);
        p.command(Command::Seek(40.0));
        p.set_volume(0.9);
        p.on_event(Event::Sessions(vec![session("a", true)]));
        let s = p.current().unwrap();
        assert!(!s.playing());
        assert_eq!(s.now(), 40.0);
        assert_eq!(p.volume(), Some(0.9));
        assert_eq!(rx.try_iter().count(), 3);
    }

    #[test]
    fn a_seek_holds_until_the_player_catches_up() {
        let (mut p, _rx) = player(|_| {}, vec![session("a", false)]);
        p.command(Command::Seek(60.0));
        std::thread::sleep(HOLD + Duration::from_millis(50));
        // Still the old position: keep showing the seek.
        p.on_event(Event::Sessions(vec![session("a", false)]));
        assert_eq!(p.current().unwrap().now(), 60.0);
        // The player arrives, a little off; its own report now counts.
        let mut s = session("a", false);
        s.position = 60.5;
        p.on_event(Event::Sessions(vec![s]));
        assert_eq!(p.current().unwrap().now(), 60.5);
        p.on_event(Event::Sessions(vec![session("a", false)]));
        assert_eq!(p.current().unwrap().now(), 0.0);
    }

    #[test]
    fn mute_restores_the_previous_volume() {
        let (mut p, _rx) = player(|_| {}, vec![session("a", true)]);
        p.set_volume(0.7);
        p.toggle_mute();
        assert_eq!(p.volume(), Some(0.0));
        p.toggle_mute();
        assert_eq!(p.volume(), Some(0.7));
    }

    #[test]
    fn previous_can_restart_first() {
        let (mut p, rx) = player(
            |c| c.controls.restart_first = true,
            vec![{
                let mut s = session("a", false);
                s.position = 30.0;
                s
            }],
        );
        p.command(Command::Previous);
        assert!(matches!(rx.try_recv(), Ok(Request::Command { command: Command::Seek(0.0), .. })));
        p.command(Command::Previous);
        assert!(matches!(rx.try_recv(), Ok(Request::Command { command: Command::Previous, .. })));
    }
}
