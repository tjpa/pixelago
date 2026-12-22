//! The engine the native app carries (its AppImage, tarball or Windows zip): where its files are, the folders it works
//! in, and what it needs from the machine (NVIDIA's CUDA 13 libraries, a models folder, a free port).
//!
//! The package's layout, beside the app's own `usr/bin/pixelago`:
//! - `usr/lib/pixelago/engine/`: `pixelago-server`
//! - `usr/lib/pixelago/web/`: the browser build, so a browser can use the engine too
//!
//! On Windows, beside the app's own `pixelago.exe`: `engine\pixelago-server.exe`, `web\`.
//!
//! Its folders: images in `~/Pictures/Pixelago` (unless set), graphs and uploaded inputs in
//! `~/.local/share/pixelago/`, CUDA libraries fetched for it in `~/.local/share/pixelago/cuda-13/` (on Windows: the
//! Pictures folder's `Pixelago`, and `%LOCALAPPDATA%\pixelago\`).

use std::path::{Path, PathBuf};

use crate::dirs::home;

/// The engine the app carries.
pub struct Bundle {
    engine: PathBuf,
    web: PathBuf,
}

/// The engine the app carries, if it carries one (not when run from a build folder).
pub fn find() -> Option<Bundle> {
    let exe = std::env::current_exe().ok()?;
    let lib = if cfg!(windows) {
        exe.parent()?.to_path_buf()
    } else {
        exe.parent()?.parent()?.join("lib").join("pixelago")
    };
    let engine = lib.join("engine");
    engine.join(SERVER).is_file().then(|| Bundle {
        engine,
        web: lib.join("web"),
    })
}

/// The engine program's file name.
const SERVER: &str = if cfg!(windows) {
    "pixelago-server.exe"
} else {
    "pixelago-server"
};

impl Bundle {
    pub fn server(&self) -> PathBuf {
        self.engine.join(SERVER)
    }
    pub fn web(&self) -> Option<PathBuf> {
        self.web.join("index.html").is_file().then(|| self.web.clone())
    }
}

/// `~/.local/share/pixelago` (or `$XDG_DATA_HOME/pixelago`; on Windows `%LOCALAPPDATA%\pixelago`).
pub fn data_dir() -> PathBuf {
    crate::dirs::data().join("pixelago")
}

/// Where the bundled engine writes images unless set: the Pictures folder's `Pixelago` (the desktop's own Pictures
/// folder, from `user-dirs.dirs` or Windows' known folders, else `~/Pictures`).
pub fn pictures_dir() -> PathBuf {
    crate::dirs::pictures().join("Pixelago")
}

/// The CUDA libraries the engine loads (cuBLAS and NVRTC from CUDA 13; cuBLAS needs cuBLASLt beside it). On Windows
/// NVRTC also loads its builtins (`nvrtc-builtins64_13N.dll`, named by the minor version) from beside it.
#[cfg(not(windows))]
pub const CUDA_LIBS: [&str; 3] = ["libcublas.so.13", "libcublasLt.so.13", "libnvrtc.so.13"];
#[cfg(windows)]
pub const CUDA_LIBS: [&str; 3] = ["cublas64_13.dll", "cublasLt64_13.dll", "nvrtc64_130_0.dll"];

/// The variable naming the folders the engine's libraries are loaded from.
pub const LIBRARY_PATH: &str = if cfg!(windows) { "PATH" } else { "LD_LIBRARY_PATH" };

/// Where the app keeps the CUDA libraries it fetched.
pub fn cuda_dir() -> PathBuf {
    data_dir().join("cuda-13")
}

/// Where the engine finds CUDA 13: on the system (no folder to add), in a folder to add (a CUDA install, or the libraries the app fetched), or nowhere.
#[derive(Clone, Debug, PartialEq)]
pub enum Cuda {
    // (on Windows every folder found is put on PATH, so this is not used there)
    #[cfg_attr(windows, allow(dead_code))]
    System,
    Folder(PathBuf),
    Missing,
}

fn has_all(dir: &Path) -> bool {
    CUDA_LIBS.iter().all(|l| dir.join(l).exists())
}

#[cfg(windows)]
pub fn cuda() -> Cuda {
    // the folders on PATH, a CUDA toolkit (CUDA_PATH, then any v13 install: CUDA 13 keeps its DLLs in bin\x64), the
    // fetched libraries; each found folder is put first on the engine's PATH
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let toolkit = |d: &Path| [d.join("bin").join("x64"), d.join("bin")];
    if let Some(p) = std::env::var_os("CUDA_PATH") {
        dirs.extend(toolkit(Path::new(&p)));
    }
    let root = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_else(|| "C:\\Program Files".into()))
        .join("NVIDIA GPU Computing Toolkit")
        .join("CUDA");
    if let Ok(rd) = std::fs::read_dir(&root) {
        let mut found: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("v13")))
            .collect();
        found.sort();
        for d in found.iter().rev() {
            dirs.extend(toolkit(d));
        }
    }
    dirs.push(cuda_dir());
    dirs.into_iter()
        .find(|d| has_all(d))
        .map_or(Cuda::Missing, Cuda::Folder)
}

#[cfg(not(windows))]
pub fn cuda() -> Cuda {
    let mut dirs: Vec<PathBuf> = std::env::var("LD_LIBRARY_PATH")
        .unwrap_or_default()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect();
    if let Ok(p) = std::env::var("CUDA_PATH") {
        dirs.push(Path::new(&p).join("lib64"));
    }
    dirs.push("/usr/local/cuda/lib64".into());
    if let Ok(rd) = std::fs::read_dir("/usr/local") {
        let mut found: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("cuda-13"))
            })
            .map(|p| p.join("lib64"))
            .collect();
        found.sort();
        dirs.extend(found.into_iter().rev());
    }
    dirs.extend(["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib"].map(PathBuf::from));
    // a system library is found by the loader without help only in its own paths; a CUDA folder needs adding
    for d in &dirs {
        if has_all(d) {
            let plain = ["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib"]
                .iter()
                .any(|p| d == Path::new(p));
            return if plain { Cuda::System } else { Cuda::Folder(d.clone()) };
        }
    }
    if has_all(&cuda_dir()) {
        Cuda::Folder(cuda_dir())
    } else {
        Cuda::Missing
    }
}

/// Whether the engine can run on this machine's NVIDIA driver (present, and new enough for CUDA 13), as the engine
/// itself finds it (`--check-driver`): Err with its reason, in words for the person at the machine.
pub fn driver(b: &Bundle) -> Result<(), String> {
    let out = crate::dirs::no_window(&mut std::process::Command::new(b.server()))
        .arg("--check-driver")
        .output()
        .map_err(|e| format!("The engine cannot be started ({}: {e}).", b.server().display()))?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Err(if said.is_empty() {
        format!("The engine could not check the NVIDIA driver ({}).", out.status)
    } else {
        said
    })
}

/// The first port from `from` that nothing listens on (on this machine).
pub fn free_port(from: u16) -> u16 {
    (from..from.saturating_add(50))
        .find(|p| std::net::TcpListener::bind(("127.0.0.1", *p)).is_ok())
        .unwrap_or(from)
}

/// Whether the engine's compiled GPU kernels are cached (else its first start compiles them, which takes a while).
pub fn kernels_cached() -> bool {
    std::fs::read_dir(crate::dirs::pixelago_cache().join("kernels")).is_ok_and(|mut d| d.next().is_some())
}

/// The models folder offered when the person has none: `Pixelago/models` in the home folder (made when it is chosen).
pub fn new_models_folder() -> PathBuf {
    home().join("Pixelago").join("models")
}

/// A path as shown to the person: the home folder as `~` (whole on Windows, where `~` means nothing).
pub fn shown_path(p: &Path) -> String {
    match p.strip_prefix(home()) {
        Ok(rest) if !cfg!(windows) && !home().as_os_str().is_empty() => Path::new("~").join(rest).display().to_string(),
        _ => p.display().to_string(),
    }
}

/// Models folders already on this machine (a `models` folder holding `diffusion_models` or `checkpoints`, as other
/// image tools keep them): in the home folder, and in any folder up to two levels below it (hidden ones skipped, but
/// `.config`), so `~/Documents/<app>/models` is found too.
pub fn models_folders() -> Vec<PathBuf> {
    let is_models = |p: &Path| p.join("diffusion_models").is_dir() || p.join("checkpoints").is_dir();
    let mut out: Vec<PathBuf> = vec![];
    let mut look = |p: PathBuf| {
        if is_models(&p) && !out.contains(&p) {
            out.push(p);
        }
    };
    let shown = |p: &Path| {
        p.is_dir()
            && p.file_name()
                .is_some_and(|n| !n.to_string_lossy().starts_with('.') || n == ".config")
    };
    let subdirs = |p: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| shown(p))
            .collect();
        v.sort();
        v
    };
    let h = home();
    look(h.join("models"));
    for a in subdirs(&h) {
        look(a.join("models"));
        for b in subdirs(&a) {
            look(b.join("models"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_models_folder_is_in_the_home_folder() {
        let p = new_models_folder();
        assert!(p.starts_with(home()) && p.ends_with("Pixelago/models"));
        #[cfg(not(windows))]
        assert_eq!(shown_path(&p), "~/Pixelago/models");
        let elsewhere = std::path::Path::new("/somewhere/models");
        assert_eq!(shown_path(elsewhere), elsewhere.display().to_string());
    }

    #[test]
    fn ports() {
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let p = held.local_addr().unwrap().port();
        assert_ne!(free_port(p), p, "a port in use is passed over");
    }
}
