//! The default output's volume through WASAPI, and which program a process is.
//!
//! Windows has no way to reach a player's own volume (such as Spotify's
//! slider), only its entry in the volume mixer, so the flyout changes the
//! system volume instead.

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Media::Audio::{Endpoints::IAudioEndpointVolume, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender},
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        },
    },
    core::{PWSTR, Result},
};

fn device() -> Result<IMMDevice> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eRender, eMultimedia)
    }
}

/// The default output's volume; 0 when muted.
pub fn system() -> Result<f32> {
    unsafe {
        let v: IAudioEndpointVolume = device()?.Activate(CLSCTX_ALL, None)?;
        Ok(if v.GetMute()?.as_bool() { 0.0 } else { v.GetMasterVolumeLevelScalar()? })
    }
}

pub fn set_system(level: f32) -> Result<()> {
    unsafe {
        let v: IAudioEndpointVolume = device()?.Activate(CLSCTX_ALL, None)?;
        if level > 0.0 && v.GetMute()?.as_bool() {
            v.SetMute(false, std::ptr::null())?;
        }
        v.SetMasterVolumeLevelScalar(level, std::ptr::null())
    }
}

/// What identifies a running program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    /// File name without extension, lower case.
    pub stem: String,
    /// Only packaged apps have one.
    pub app_id: String,
}

impl Process {
    pub fn of(pid: u32) -> Option<Self> {
        unsafe {
            let h: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buffer = [0u16; 1024];
            let mut n = buffer.len() as u32;
            let path = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut n)
                .map(|()| String::from_utf16_lossy(&buffer[..n as usize]));
            let mut n = buffer.len() as u32;
            let app_id = match GetApplicationUserModelId(h, &mut n, Some(PWSTR(buffer.as_mut_ptr()))).0 {
                0 => String::from_utf16_lossy(&buffer[..n.saturating_sub(1) as usize]),
                _ => String::new(),
            };
            let _ = CloseHandle(h);
            let path = path.ok()?;
            let stem = std::path::Path::new(&path).file_stem()?.to_string_lossy().to_lowercase();
            Some(Self { stem, app_id })
        }
    }

    /// Whether this process belongs to the media session `app_id`, shown to
    /// the user as `name`. Classic programs choose their id freely, so the
    /// file name has to turn up in one or the other.
    pub fn belongs_to(&self, app_id: &str, name: &str) -> bool {
        if !self.app_id.is_empty() && self.app_id.eq_ignore_ascii_case(app_id) {
            return true;
        }
        let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let (stem, id, name) = (plain(&self.stem), plain(app_id), plain(name));
        stem.len() >= 3 && (id.contains(&stem) || name.contains(&stem) || (name.len() >= 3 && stem.contains(&name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processes_are_matched_to_sessions() {
        let p = |stem: &str, id: &str| Process { stem: stem.into(), app_id: id.into() };
        assert!(p("spotify", "").belongs_to("Spotify.exe", "Spotify"));
        assert!(p("msedge", "").belongs_to("MSEdge", "Microsoft Edge"));
        // Firefox uses a hash as its id.
        assert!(p("firefox", "").belongs_to("308046B0AF4A39CB", "Firefox"));
        let zune = "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic";
        assert!(p("microsoft.media.player", zune).belongs_to(zune, "Media Player"));
        assert!(!p("chrome", "").belongs_to("Spotify.exe", "Spotify"));
        assert!(!p("vlc", "").belongs_to("Chrome", "Google Chrome"));
    }
}
