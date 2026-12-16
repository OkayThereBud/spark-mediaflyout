//! The system volume, through the command line tool of the running sound server.
//!
//! Both tools ship with their sound server, so this needs no client library
//! and works the same on PipeWire and PulseAudio.

use std::process::{Command, Stdio};

use crate::{
    config::LinuxMixer,
    error::{Error, Result},
};

fn run(tool: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(tool)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::Platform(format!("{tool} could not be started: {e}")))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    Err(Error::Platform(format!("{tool}: {}", String::from_utf8_lossy(&out.stderr).trim())))
}

/// The tools to try, in order.
fn tools(m: LinuxMixer) -> &'static [LinuxMixer] {
    match m {
        LinuxMixer::Auto => &[LinuxMixer::Wpctl, LinuxMixer::Pactl],
        LinuxMixer::Wpctl => &[LinuxMixer::Wpctl],
        LinuxMixer::Pactl => &[LinuxMixer::Pactl],
    }
}

fn first<T>(m: LinuxMixer, f: impl Fn(LinuxMixer) -> Result<T>) -> Result<T> {
    let mut last = Error::Platform("no mixer tool is configured".into());
    for t in tools(m) {
        match f(*t) {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

pub fn get(m: LinuxMixer) -> Result<f32> {
    first(m, |t| {
        let text = match t {
            LinuxMixer::Pactl => run("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])?,
            _ => run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?,
        };
        let v = if t == LinuxMixer::Pactl { parse_pactl(&text) } else { parse_wpctl(&text) };
        v.map(|v| v.clamp(0.0, 1.0)).ok_or_else(|| Error::Platform(format!("unexpected mixer answer: {}", text.trim())))
    })
}

pub fn set(m: LinuxMixer, v: f32) -> Result<()> {
    let v = v.clamp(0.0, 1.0);
    first(m, |t| {
        match t {
            LinuxMixer::Pactl => run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &format!("{:.0}%", v * 100.0)])?,
            _ => run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &format!("{v:.3}")])?,
        };
        Ok(())
    })
}

/// `Volume: 0.45 [MUTED]`
fn parse_wpctl(s: &str) -> Option<f32> {
    s.split_whitespace().nth(1)?.parse().ok()
}

/// `Volume: front-left: 29491 /  45% / -20.81 dB, ...`
fn parse_pactl(s: &str) -> Option<f32> {
    let n: f32 = s.split_whitespace().find_map(|w| w.strip_suffix('%'))?.parse().ok()?;
    Some(n / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_answers_are_understood() {
        assert_eq!(parse_wpctl("Volume: 0.45 [MUTED]\n"), Some(0.45));
        let s = "Volume: front-left: 29491 /  45% / -20.81 dB,   front-right: 29491 /  45% / -20.81 dB\n";
        assert_eq!(parse_pactl(s), Some(0.45));
        assert_eq!(parse_pactl("No PulseAudio daemon running"), None);
        assert_eq!(parse_wpctl(""), None);
    }
}
