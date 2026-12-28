//! The user's folders, per system (native only).
//!
//! - Linux (and other Unix): the XDG folders (`$XDG_CONFIG_HOME` or `~/.config`, `$XDG_DATA_HOME` or
//!   `~/.local/share`, `$XDG_CACHE_HOME` or `~/.cache`), Pictures and Downloads from `user-dirs.dirs`.
//! - Windows: settings in `%APPDATA%` (Roaming), data and caches in `%LOCALAPPDATA%`, Pictures and Downloads from the
//!   shell's known folders (so a folder moved elsewhere, or into OneDrive, is followed).

use std::path::PathBuf;

/// The user's home folder (`$HOME`; on Windows `%USERPROFILE%`).
pub fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    PathBuf::from(std::env::var_os(var).unwrap_or_default())
}

fn var_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Where settings go: `$XDG_CONFIG_HOME` or `~/.config`; on Windows `%APPDATA%`.
pub fn config() -> PathBuf {
    if cfg!(windows) {
        var_dir("APPDATA").unwrap_or_else(|| home().join("AppData").join("Roaming"))
    } else {
        var_dir("XDG_CONFIG_HOME").unwrap_or_else(|| home().join(".config"))
    }
}

/// Where data goes: `$XDG_DATA_HOME` or `~/.local/share`; on Windows `%LOCALAPPDATA%`.
pub fn data() -> PathBuf {
    if cfg!(windows) {
        local_app_data()
    } else {
        var_dir("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local").join("share"))
    }
}

/// `%LOCALAPPDATA%` (Windows).
fn local_app_data() -> PathBuf {
    var_dir("LOCALAPPDATA").unwrap_or_else(|| home().join("AppData").join("Local"))
}

/// Pixelago's cache folder, the one the engine keeps its compiled kernels in: `$XDG_CACHE_HOME/pixelago` or
/// `~/.cache/pixelago`; on Windows `%LOCALAPPDATA%\pixelago\cache`.
pub fn pixelago_cache() -> PathBuf {
    if cfg!(windows) {
        local_app_data().join("pixelago").join("cache")
    } else {
        var_dir("XDG_CACHE_HOME")
            .unwrap_or_else(|| home().join(".cache"))
            .join("pixelago")
    }
}

/// The Pictures folder: the desktop's own (from `user-dirs.dirs`), else `~/Pictures`.
pub fn pictures() -> PathBuf {
    #[cfg(windows)]
    if let Some(p) = win::known_folder(&win::FOLDERID_PICTURES) {
        return p;
    }
    user_dir("XDG_PICTURES_DIR", &config()).unwrap_or_else(|| home().join("Pictures"))
}

/// The Downloads folder: the desktop's own (from `~/.config/user-dirs.dirs`), else `~/Downloads`, else home.
pub fn downloads() -> PathBuf {
    let home = home();
    #[cfg(windows)]
    let named = win::known_folder(&win::FOLDERID_DOWNLOADS);
    #[cfg(not(windows))]
    let named = user_dir("XDG_DOWNLOAD_DIR", &home.join(".config"));
    [named, Some(home.join("Downloads"))]
        .into_iter()
        .flatten()
        .find(|d| d.is_dir())
        .unwrap_or(home)
}

/// A folder named in `user-dirs.dirs` in `cfg` (Linux desktops), `$HOME` filled in.
fn user_dir(key: &str, cfg: &std::path::Path) -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    let text = std::fs::read_to_string(cfg.join("user-dirs.dirs")).ok()?;
    let v = text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('='))?;
    Some(PathBuf::from(
        v.trim()
            .trim_matches('"')
            .replace("$HOME", &home().display().to_string()),
    ))
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;

    #[repr(C)]
    pub struct Guid(u32, u16, u16, [u8; 8]);

    /// {33E28130-4E1E-4676-835A-98395C3BC3BB}
    pub const FOLDERID_PICTURES: Guid = Guid(
        0x33E2_8130,
        0x4E1E,
        0x4676,
        [0x83, 0x5A, 0x98, 0x39, 0x5C, 0x3B, 0xC3, 0xBB],
    );
    /// {374DE290-123F-4565-9164-39C4925E467B}
    pub const FOLDERID_DOWNLOADS: Guid = Guid(
        0x374D_E290,
        0x123F,
        0x4565,
        [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B],
    );

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: *mut c_void, path: *mut *mut u16) -> i32;
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoTaskMemFree(p: *mut c_void);
    }

    /// A known folder's path (the shell's, so a moved folder is followed).
    pub fn known_folder(id: &Guid) -> Option<PathBuf> {
        let mut p: *mut u16 = std::ptr::null_mut();
        let hr = unsafe { SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p) };
        let out = (hr >= 0 && !p.is_null()).then(|| {
            let n = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
            PathBuf::from(std::ffi::OsString::from_wide(unsafe {
                std::slice::from_raw_parts(p, n)
            }))
        });
        // (freed even when the call failed, as the shell asks)
        unsafe { CoTaskMemFree(p as *mut c_void) };
        out
    }
}

/// Process creation flags for a program the app starts in the background: on Windows no console window of its own
/// (the app is a windowed program, so a console program it starts would open one).
#[cfg(windows)]
pub fn no_window(c: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    c.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(not(windows))]
pub fn no_window(c: &mut std::process::Command) -> &mut std::process::Command {
    c
}

/// Opens `path` as the desktop does: a folder in its file manager, a file in the program it has for its kind.
#[cfg(not(target_arch = "wasm32"))]
pub fn open(path: &std::path::Path) -> Result<(), String> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(path)
        .spawn()
        // (waited on aside, so it leaves no zombie behind)
        .map(|mut c| drop(std::thread::spawn(move || c.wait())))
        .map_err(|e| format!("{program}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_absolute() {
        for d in [home(), config(), data(), pixelago_cache(), pictures(), downloads()] {
            assert!(d.is_absolute(), "{}", d.display());
        }
        #[cfg(windows)]
        assert!(win::known_folder(&win::FOLDERID_PICTURES).is_some_and(|p| p.is_absolute()));
    }
}
