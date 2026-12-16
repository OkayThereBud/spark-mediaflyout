//! A simulated player with fictional tracks, so every control can be tried
//! without any media app running.

use std::{sync::Arc, time::Instant};

use super::{Art, Caps, Command, Playback, Repeat, Session, Track, covers};

/// Title, artist, album, length in seconds.
const TRACKS: &[(&str, &str, &str, f64)] = &[
    ("Low Sun Over Salt", "Marrow & Pine", "Evaporite", 227.0),
    ("Interference", "Oto Vance", "Moiré Studies", 194.0),
    ("Every Window Lit", "The Night Concierge", "Twenty-Sixth Floor", 261.0),
    ("Paper Dahlia", "Ines Aldana", "Cut Flowers", 183.0),
    ("What the Tide Forgot to Carry Back Home", "Halden Fjord Ensemble", "Letters in Low Water", 318.0),
];

pub struct Demo {
    session: Session,
    index: usize,
    art: Vec<Option<Arc<Art>>>,
    /// xorshift state for shuffle.
    seed: u32,
}

impl Default for Demo {
    fn default() -> Self {
        let mut session = Session::new("demo", "Demo player");
        session.volume = Some(0.64);
        session.playback = Playback::Playing;
        session.caps =
            Caps { play_pause: true, next: true, previous: true, seek: true, shuffle: true, repeat: true, volume: true };
        let mut demo = Self { session, index: 0, art: vec![None; TRACKS.len()], seed: 0x9E37_79B9 };
        demo.load(0);
        demo.session.position = 71.0;
        demo
    }
}

impl Demo {
    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn load(&mut self, index: usize) {
        self.index = index;
        let (title, artist, album, duration) = TRACKS[index];
        self.session.track = Track { title: title.into(), artist: artist.into(), album: album.into() };
        self.session.duration = duration;
        self.session.position = 0.0;
        self.session.stamp = Instant::now();
        let art = self.art[index].get_or_insert_with(|| Arc::new(Art::new(covers::render(index, 480))));
        self.session.art = Some(art.clone());
    }

    /// Moves on at the end of a track. Returns true if the track changed.
    pub fn tick(&mut self) -> bool {
        if !self.session.playing() || self.session.now() < self.session.duration {
            return false;
        }
        if self.session.repeat == Repeat::One {
            self.load(self.index);
        } else if self.index + 1 == TRACKS.len() && self.session.repeat == Repeat::Off && !self.session.shuffle {
            self.load(0);
            self.session.playback = Playback::Paused;
        } else {
            self.advance();
        }
        true
    }

    fn advance(&mut self) {
        let n = TRACKS.len();
        let next = if self.session.shuffle {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            // Never the same track twice in a row.
            (self.index + 1 + self.seed as usize % (n - 1)) % n
        } else {
            (self.index + 1) % n
        };
        self.load(next);
    }

    pub fn command(&mut self, c: &Command) {
        match c {
            Command::Next => self.advance(),
            Command::Previous => self.load((self.index + TRACKS.len() - 1) % TRACKS.len()),
            other => self.session.apply(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_works() {
        let mut d = Demo::default();
        let first = d.session().track.title.clone();
        d.command(&Command::Next);
        assert_ne!(d.session().track.title, first);
        d.command(&Command::Previous);
        assert_eq!(d.session().track.title, first);
        d.command(&Command::PlayPause);
        assert!(!d.session().playing());
        d.command(&Command::Shuffle(true));
        for _ in 0..12 {
            let before = d.index;
            d.command(&Command::Next);
            assert_ne!(d.index, before);
        }
    }

    #[test]
    fn repeat_modes_at_the_end() {
        let mut d = Demo::default();
        d.load(TRACKS.len() - 1);
        d.command(&Command::Seek(9999.0));
        assert!(d.tick());
        assert_eq!((d.index, d.session().playing()), (0, false));
        d.command(&Command::PlayPause);
        d.command(&Command::Repeat(Repeat::One));
        d.command(&Command::Seek(9999.0));
        assert!(d.tick());
        assert_eq!((d.index, d.session().playing()), (0, true));
    }
}
