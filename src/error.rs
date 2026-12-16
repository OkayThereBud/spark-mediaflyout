//! The application error type.

use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// The graphics stack could not be brought up.
    Graphics(String),
    /// The window system refused something essential.
    Window(String),
    Io(std::io::Error),
    /// A platform service (media, volume, autostart) failed.
    Platform(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Graphics(e) => write!(f, "graphics: {e}"),
            Error::Window(e) => write!(f, "window: {e}"),
            Error::Io(e) => write!(f, "file: {e}"),
            Error::Platform(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

#[cfg(windows)]
impl From<windows::core::Error> for Error {
    fn from(e: windows::core::Error) -> Self {
        Error::Platform(e.to_string())
    }
}
