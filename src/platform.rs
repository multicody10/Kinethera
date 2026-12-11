use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{Media::Audio::*, UI::Controls::Dialogs::*};

pub fn choose(kind: &str, save: bool) -> Option<PathBuf> {
    let (label, pattern, ext) = match kind {
        "film" => ("Kinethera project", "*.kine", "kine"),
        "export" => ("MPEG 4 video", "*.mp4", "mp4"),
        "image" => ("PNG or JPEG", "*.png;*.jpg;*.jpeg", "png"),
        "audio" => ("Audio", "*.wav;*.mp3;*.ogg;*.flac;*.m4a;*.aac", "wav"),
        _ => ("Video", "*.mp4;*.mov;*.mkv;*.avi;*.webm", "mp4"),
    };
    let filter: Vec<_> = format!("{label}\0{pattern}\0\0").encode_utf16().collect();
    let suffix: Vec<_> = ext.encode_utf16().chain([0]).collect();
    let mut buf = vec![0u16; 32768];
    // The UTF16 buffers remain allocated for the modal dialog's lifetime.
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrDefExt = suffix.as_ptr();
        ofn.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        let ok = if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        };
        (ok != 0).then(|| {
            PathBuf::from(OsString::from_wide(
                &buf[..buf.iter().position(|&x| x == 0).unwrap_or(buf.len())],
            ))
        })
    }
}
pub fn play(path: &Path) -> bool {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        PlaySoundW(
            wide.as_ptr(),
            null_mut(),
            SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
        ) != 0
    }
}
pub fn stop() {
    unsafe {
        PlaySoundW(std::ptr::null(), null_mut(), 0);
    }
}
