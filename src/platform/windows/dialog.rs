//! The system's open and save dialogs.

use std::path::PathBuf;

use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FOS_FORCEFILESYSTEM, FileOpenDialog, FileSaveDialog, IFileDialog, SIGDN_FILESYSPATH,
        },
    },
    core::{HSTRING, PCWSTR, Result},
};
use winit::window::Window;

use crate::platform::{Pick, Signal, Sink};

/// Asks for a file in front of `owner` without blocking it.
pub fn pick_file(owner: &Window, what: Pick, sink: Sink) {
    let owner = super::hwnd(owner).map(|h| h.0 as isize);
    let body = move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        match ask(owner.map(|h| HWND(h as *mut _)), what) {
            Ok(path) => sink(Signal::Picked(what, path)),
            // Cancelling also ends up here.
            Err(e) => log::debug!("no file chosen: {e}"),
        }
        CoUninitialize();
    };
    if let Err(e) = std::thread::Builder::new().name("dialog".into()).spawn(body) {
        log::error!("cannot open the file dialog: {e}");
    }
}

unsafe fn ask(owner: Option<HWND>, what: Pick) -> Result<PathBuf> {
    unsafe {
        let class = if what == Pick::Export { &FileSaveDialog } else { &FileOpenDialog };
        let dialog: IFileDialog = CoCreateInstance(class, None, CLSCTX_ALL)?;
        let (name, extensions) = what.filter();
        let pattern = extensions.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
        // Both have to outlive the call that uses them.
        let (name, pattern) = (HSTRING::from(name), HSTRING::from(pattern));
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }])?;
        dialog.SetTitle(&HSTRING::from(what.title()))?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM)?;
        if what == Pick::Export {
            dialog.SetDefaultExtension(&HSTRING::from(extensions[0]))?;
            dialog.SetFileName(&HSTRING::from("mediaflyout-settings.toml"))?;
        }
        dialog.Show(owner)?;
        let text = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(text.to_hstring().to_os_string());
        CoTaskMemFree(Some(text.0.cast()));
        Ok(path)
    }
}
