//! The command line.

use std::path::PathBuf;

use crate::{
    app,
    config::{Config, Store},
    error::Result,
    input::Remote,
    logging, paths, platform,
};

const HELP: &str = "\
Spark Media Flyout: shows and controls what is playing.

Usage: spark-mediaflyout [COMMAND] [OPTIONS]

Commands go to the running instance, or start one:
  toggle, show, hide      the flyout
  settings, studio        the settings window, or its design page
  play-pause, next, previous, volume-up, volume-down
  quit

Options:
  --background            start without showing anything
  --config <FILE>         use this settings file
  --version, --help
";

#[derive(Debug, Default, PartialEq)]
struct Args {
    command: Option<Remote>,
    background: bool,
    config: Option<PathBuf>,
    print: Option<String>,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut out = Args::default();
    let mut args = args;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--background" => out.background = true,
            "--config" => out.config = Some(args.next().ok_or("--config needs a file")?.into()),
            "--help" | "-h" => out.print = Some(HELP.into()),
            "--version" | "-V" => out.print = Some(concat!("spark-mediaflyout ", env!("CARGO_PKG_VERSION"), "\n").into()),
            c => match Remote::parse(c) {
                Some(r) if out.command.is_none() => out.command = Some(r),
                _ => return Err(format!("unexpected argument \"{c}\", try --help")),
            },
        }
    }
    Ok(out)
}

/// Runs the program and returns its exit code.
pub fn main() -> i32 {
    platform::attach_console();
    logging::init();
    let args = match parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    if let Some(text) = args.print {
        print!("{text}");
        return 0;
    }
    if let Some(f) = args.config {
        paths::set_config_file(f);
    }
    let result = if platform::claim() {
        match args.command {
            // Nothing is running, so there is nothing to hide or quit.
            Some(Remote::Hide | Remote::Quit) => return 0,
            Some(c) => app::run(Some(if c == Remote::Toggle { Remote::Show } else { c })),
            None => app::run(first(args.background)),
        }
    } else if args.background {
        Ok(())
    } else {
        // Starting the app again is how people look for it.
        platform::hand_over(args.command.unwrap_or(Remote::Show))
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            log::error!("{e}");
            1
        }
    }
}

/// What to show when started without a command.
fn first(background: bool) -> Option<Remote> {
    if background {
        return None;
    }
    let cfg: Config = Store::open(paths::config_file()).1.config;
    cfg.general.open_on_launch.then_some(Remote::Show)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<Args, String> {
        parse(s.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn arguments() {
        assert_eq!(p("").unwrap(), Args::default());
        assert_eq!(p("next").unwrap().command, Some(Remote::Next));
        let a = p("--background --config a.toml").unwrap();
        assert!(a.background && a.config == Some("a.toml".into()));
        for bad in ["--config", "dance", "next previous"] {
            assert!(p(bad).is_err(), "{bad}");
        }
        for (name, r) in Remote::ALL {
            assert_eq!(p(name).unwrap().command, Some(*r));
            assert!(HELP.contains(name), "{name} is not documented");
        }
    }
}
