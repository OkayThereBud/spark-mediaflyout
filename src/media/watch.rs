//! Notices the changes the flyout opens for by itself.

use std::collections::HashMap;

use super::{Playback, Player, Session, Track};

/// Compares each report of the players with the one before.
#[derive(Debug, Default)]
pub struct Watch {
    track: Option<Track>,
    /// How each player was when last seen.
    seen: HashMap<String, Seen>,
}

/// A player as it was last seen. The position keeps counting, because reports
/// only come when something changes.
#[derive(Clone, Debug)]
struct Seen {
    playing: bool,
    session: Session,
}

/// A song this far in, in seconds, can be sent back to its start.
const UNDER_WAY: f64 = 2.5;
/// Up to here a song counts as being at its start.
const START: f64 = 2.0;

impl Seen {
    /// Whether `now` is the same song, sent back to its start. A song that
    /// repeats after reaching its end was not sent.
    fn restarted(&self, now: &Session) -> bool {
        let (was, at) = (self.session.now(), now.now());
        let ended = self.session.duration > 0.0 && was > self.session.duration - 2.0;
        self.session.track == now.track && was > UNDER_WAY && at < START && !ended
    }
}

impl Watch {
    /// Call after every report. True if a new track started, the same one was
    /// sent back to its start, or the player on display began or ceased to play.
    pub fn see(&mut self, player: &Player) -> bool {
        let before = std::mem::take(&mut self.seen);
        self.seen = states(player, &before);
        let Some(shown) = player.current().filter(|_| !player.is_demo()) else { return false };
        let now = self.seen.get(&shown.id).is_some_and(|s| s.playing);
        // A player that just appeared has not been switched.
        let old = before.get(&shown.id);
        let switched = old.is_some_and(|old| old.playing != now);
        let restarted = now && old.is_some_and(|old| old.restarted(shown));
        let track = !shown.track.title.is_empty() && self.track.as_ref() != Some(&shown.track);
        // Nor is the first track after starting a change.
        let next = track && self.track.is_some() && now;
        if track {
            self.track = Some(shown.track.clone());
        }
        next || switched || restarted
    }

    /// Call after the app's own windows acted on the player, so that their
    /// buttons do not count as a change from outside.
    pub fn settle(&mut self, player: &Player) {
        self.seen = states(player, &self.seen);
    }
}

fn states(player: &Player, before: &HashMap<String, Seen>) -> HashMap<String, Seen> {
    let state = |s: &Session| match s.playback {
        Playback::Playing => true,
        // Players pass through this between tracks.
        Playback::Loading => before.get(&s.id).is_some_and(|b| b.playing),
        Playback::Paused | Playback::Stopped => false,
    };
    player.sessions().map(|s| (s.id.clone(), Seen { playing: state(s), session: s.clone() })).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::{
        config::Config,
        media::{Command, Event},
    };

    fn session(id: &str, title: &str, playback: Playback) -> Session {
        let mut s = Session::new(id, id);
        s.track.title = title.into();
        s.playback = playback;
        s
    }

    const OPEN: bool = true;
    const QUIET: bool = false;

    struct Rig(Player, Watch);

    impl Rig {
        fn new() -> Self {
            Self(Player::new(&Config::default(), Some(mpsc::channel().0)), Watch::default())
        }
        fn report(&mut self, list: &[(&str, &str, Playback)]) -> bool {
            let list = list.iter().map(|(id, title, p)| session(id, title, *p)).collect();
            self.0.on_event(Event::Sessions(list));
            self.1.see(&self.0)
        }
    }

    #[test]
    fn play_pause_and_stop_count_but_starting_up_does_not() {
        use Playback::*;
        let mut r = Rig::new();
        assert_eq!(r.report(&[]), QUIET);
        assert_eq!(r.report(&[("a", "One", Playing)]), QUIET);
        assert_eq!(r.report(&[("a", "One", Playing)]), QUIET);
        assert_eq!(r.report(&[("a", "One", Paused)]), OPEN);
        assert_eq!(r.report(&[("a", "One", Playing)]), OPEN);
        assert_eq!(r.report(&[("a", "One", Stopped)]), OPEN);
        // Closing a player is not a key press.
        assert_eq!(r.report(&[]), QUIET);
    }

    #[test]
    fn a_new_track_opens_once_even_while_it_loads() {
        use Playback::*;
        let mut r = Rig::new();
        r.report(&[("a", "One", Playing)]);
        assert_eq!(r.report(&[("a", "Two", Loading)]), OPEN);
        assert_eq!(r.report(&[("a", "Two", Playing)]), QUIET);
        // Browsing in a paused player is not worth a visit.
        r.report(&[("a", "Two", Paused)]);
        assert_eq!(r.report(&[("a", "Three", Paused)]), QUIET);
    }

    #[test]
    fn the_player_that_was_paused_stays_on_display() {
        use Playback::*;
        let mut r = Rig::new();
        r.report(&[("spotify", "One", Paused), ("firefox", "Clip", Playing)]);
        assert_eq!(r.report(&[("spotify", "One", Paused), ("firefox", "Clip", Paused)]), OPEN);
        assert_eq!(r.0.current().unwrap().id, "firefox");
        // A player in the background changes without a visit.
        r.report(&[("spotify", "One", Playing), ("firefox", "Clip", Playing)]);
        assert_eq!(r.0.current().unwrap().id, "spotify");
        assert_eq!(r.report(&[("spotify", "One", Playing), ("firefox", "Clip", Paused)]), QUIET);
    }

    #[test]
    fn our_own_buttons_do_not_count() {
        use Playback::*;
        let mut r = Rig::new();
        r.report(&[("a", "One", Playing)]);
        r.0.command(Command::PlayPause);
        r.1.settle(&r.0);
        assert_eq!(r.report(&[("a", "One", Paused)]), QUIET);
        // A hotkey goes straight to the player, and does.
        r.0.command(Command::PlayPause);
        assert_eq!(r.report(&[("a", "One", Playing)]), OPEN);
    }

    #[test]
    fn going_back_to_the_start_opens_but_repeating_does_not() {
        let mut r = Rig::new();
        let mut at = |position: f64| {
            let mut s = session("a", "One", Playback::Playing);
            (s.position, s.duration) = (position, 200.0);
            r.0.on_event(Event::Sessions(vec![s]));
            r.1.see(&r.0)
        };
        assert_eq!(at(40.0), QUIET);
        assert_eq!(at(0.0), OPEN);
        assert_eq!(at(0.3), QUIET);
        // Jumping about within the song is not going back to its start.
        assert_eq!(at(90.0), QUIET);
        assert_eq!(at(60.0), QUIET);
        assert_eq!(at(199.5), QUIET);
        assert_eq!(at(0.1), QUIET);
    }
}
