//! Fetching NVIDIA's CUDA 13 libraries for the bundled engine when the machine has none (into the
//! app's own folder, never installed system-wide). The libraries come from NVIDIA's packages on PyPI (plain
//! zip files), pinned and checked against their SHA-256; only the shared libraries are kept, in
//! `~/.local/share/pixelago/cuda-13/` (on Windows the wheels' DLLs, from their `bin` folders, in
//! `%LOCALAPPDATA%\pixelago\cuda-13\`). The download runs on its own thread (by `download`); the app shows its
//! progress and can stop it. A download stopped or cut short leaves the wheels as far as they came in a work folder
//! beside the libraries' (`.cuda-fetch`), and the next one carries on from them.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::download::{self, Phase, Want};

/// A package to fetch: a name to show, where it is, its size and its SHA-256.
pub struct Wheel {
    pub name: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// cuBLAS 13.6.0.2 and NVRTC 13.3.33, the versions the engine is tested with.
#[cfg(not(windows))]
pub const WHEELS: [Wheel; 2] = [
    Wheel {
        name: "cuBLAS",
        url: "https://files.pythonhosted.org/packages/fd/6c/173c7a3db77a6592210f73f194f0f8ed5e51b6ec61cfed7b1eee06ac5fd3/nvidia_cublas-13.6.0.2-py3-none-manylinux_2_27_x86_64.whl",
        size: 410_473_152,
        sha256: "b82c80c886cea6da6e149a5c3bdba274f12b7e4ec4b00a050b916b0446fb4153",
    },
    Wheel {
        name: "NVRTC",
        url: "https://files.pythonhosted.org/packages/8b/2c/86916c8a34dcdb0c3ddd1c0e30545041bd781184e437b9cb76fcda70560b/nvidia_cuda_nvrtc-13.3.33-py3-none-manylinux2010_x86_64.manylinux_2_12_x86_64.whl",
        size: 51_110_910,
        sha256: "82530788b8c6164a54d3fd9ae8bcca8893d397c4aeb998861982a03bbe41e204",
    },
];

/// cuBLAS 13.6.0.2 and NVRTC 13.3.33 for Windows x86-64 (the same versions' win_amd64 wheels).
#[cfg(windows)]
pub const WHEELS: [Wheel; 2] = [
    Wheel {
        name: "cuBLAS",
        url: "https://files.pythonhosted.org/packages/08/8f/890a96ea1ff615100296977cce23296052dcb8c114d4e451201ec39df9bf/nvidia_cublas-13.6.0.2-py3-none-win_amd64.whl",
        size: 394_568_225,
        sha256: "3b5bcd6bfb6f65010ebf195851bcb9b2aa34b9fe08479432002991c1fe84b67d",
    },
    Wheel {
        name: "NVRTC",
        url: "https://files.pythonhosted.org/packages/a1/42/edce72f2c5a0f587168109c867f25f4a9a6cd7289ecf0d68ed2b1070f273/nvidia_cuda_nvrtc-13.3.33-py3-none-win_amd64.whl",
        size: 45_319_163,
        sha256: "7d2af818851c0c224d5f92221e9226e51ee23c236df4b51f9194563979c888be",
    },
];

/// The whole download, in bytes.
pub fn total() -> u64 {
    WHEELS.iter().map(|w| w.size).sum()
}

/// How the fetch is going.
#[derive(Clone, Default)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    /// what it is doing: "Downloading cuBLAS", "Unpacking NVRTC"
    pub stage: String,
    /// set when it ends: Ok, or why it failed
    pub result: Option<Result<(), String>>,
    /// it ended because it was asked to stop (`result` is then an error)
    pub stopped: bool,
}

/// A fetch under way.
pub struct Fetch {
    progress: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
}

impl Fetch {
    /// Starts fetching `wheels` into `dest` (on its own thread).
    pub fn start(dest: PathBuf, wheels: &'static [Wheel]) -> Fetch {
        let progress = Arc::new(Mutex::new(Progress {
            total: wheels.iter().map(|w| w.size).sum(),
            ..Default::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (progress.clone(), stop.clone());
        std::thread::spawn(move || {
            let r = fetch_all(&dest, wheels, &p, &s);
            if let Ok(mut g) = p.lock() {
                g.stopped = r.is_err() && s.load(Ordering::Relaxed);
                g.result = Some(r);
            }
        });
        Fetch { progress, stop }
    }

    pub fn progress(&self) -> Progress {
        self.progress.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Stops after the current read; what was fetched stays, to carry on from.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn set(p: &Mutex<Progress>, f: impl FnOnce(&mut Progress)) {
    if let Ok(mut g) = p.lock() {
        f(&mut g);
    }
}

/// Every wheel downloaded, checked and unpacked into a folder beside `dest`, which then takes `dest`'s place (so a
/// fetch cut short never leaves a half-filled `dest`). The wheels are downloaded into the work folder `.cuda-fetch`
/// beside `dest` and kept there until all are unpacked, so a fetch cut short carries on from them.
fn fetch_all(dest: &Path, wheels: &[Wheel], p: &Mutex<Progress>, stop: &AtomicBool) -> Result<(), String> {
    let parent = dest.parent().ok_or("no folder for the libraries")?;
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let work = parent.join(".cuda-fetch");
    let libs = work.join("lib");
    // (libraries a fetch cut short had begun to unpack: unpacked again)
    let _ = std::fs::remove_dir_all(&libs);
    std::fs::create_dir_all(&libs).map_err(|e| format!("{}: {e}", libs.display()))?;
    let mut before = 0;
    for w in wheels {
        set(p, |g| g.stage = format!("Downloading {}", w.name));
        let file = work.join(format!("{}.whl", w.name));
        download(w, &file, p, before, stop)?;
        before += w.size;
        set(p, |g| g.stage = format!("Unpacking {}", w.name));
        unpack(&file, &libs)?;
    }
    let _ = std::fs::remove_dir_all(dest);
    std::fs::rename(&libs, dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let _ = std::fs::remove_dir_all(&work);
    set(p, |g| g.stage = "Done".into());
    Ok(())
}

/// Downloads a wheel to `to` (carrying on from what is there), checking its size and SHA-256; `before` is the bytes
/// of the wheels before it, for the progress.
fn download(w: &Wheel, to: &Path, p: &Mutex<Progress>, before: u64, stop: &AtomicBool) -> Result<(), String> {
    let want = Want {
        url: w.url,
        size: Some(w.size),
        sha256: Some(w.sha256),
    };
    let mut progress = |phase, done| {
        set(p, |g| {
            g.done = before + done;
            g.stage = match phase {
                Phase::Resuming => format!("Checking what came of {}", w.name),
                Phase::Fetching => format!("Downloading {}", w.name),
            };
        })
    };
    download::download(want, to, stop, &mut progress, &mut |_| {}).map_err(|e| match e {
        download::Error::Request(e) | download::Error::CutShort(e) => format!("{}: {e}", w.name),
        e if e.disk_full() => format!("the disk is full ({})", to.display()),
        download::Error::File(e) => format!("{}: {e}", to.display()),
        download::Error::Stopped => "stopped; what came is kept, to carry on from".into(),
        download::Error::TooLarge | download::Error::Mismatch => format!(
            "{} did not arrive whole (its size or checksum is wrong); try again",
            w.name
        ),
    })
}

/// A wheel entry's file name when it is a shared library to keep: `.../lib/libX.so...` (on Windows a DLL anywhere
/// under a `bin` folder: NVIDIA's win_amd64 wheels keep them in `nvidia/cu13/bin/x86_64/`).
fn library(entry: &str, windows: bool) -> Option<&str> {
    let (dir, file) = entry.rsplit_once('/')?;
    let keep = if windows {
        dir.split('/').any(|d| d == "bin") && file.to_ascii_lowercase().ends_with(".dll")
    } else {
        (dir == "lib" || dir.ends_with("/lib")) && file.starts_with("lib") && file.contains(".so")
    };
    keep.then_some(file)
}

/// Takes a wheel's shared libraries into `libs`.
fn unpack(wheel: &Path, libs: &Path) -> Result<(), String> {
    let f = std::fs::File::open(wheel).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("{}: {e}", wheel.display()))?;
    let mut took = 0;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = e.name().map_err(|e| e.to_string())?.to_string();
        let Some(file) = library(&name, cfg!(windows)) else {
            continue;
        };
        let to = libs.join(file);
        let mut out = std::fs::File::create(&to).map_err(|e| format!("{}: {e}", to.display()))?;
        std::io::copy(&mut e, &mut out).map_err(|e| format!("{}: {e}", to.display()))?;
        took += 1;
    }
    if took == 0 {
        return Err(format!("{} holds no libraries", wheel.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::Write;

    #[test]
    fn libraries_are_picked_per_system() {
        assert_eq!(
            library("nvidia/cu13/lib/libcublas.so.13", false),
            Some("libcublas.so.13")
        );
        assert_eq!(library("nvidia/cu13/include/cublas.h", false), None);
        assert_eq!(library("nvidia/cu13/bin/cublas64_13.dll", false), None);
        assert_eq!(
            library("nvidia/cu13/bin/cublas64_13.dll", true),
            Some("cublas64_13.dll")
        );
        assert_eq!(
            library("nvidia/cu13/bin/nvrtc-builtins64_133.DLL", true),
            Some("nvrtc-builtins64_133.DLL")
        );
        assert_eq!(library("nvidia/cu13/lib/x64/cublas.lib", true), None);
        // (the layout of NVIDIA's win_amd64 wheels, as cuBLAS 13.6.0.2's holds it)
        assert_eq!(
            library("nvidia/cu13/bin/x86_64/cublasLt64_13.dll", true),
            Some("cublasLt64_13.dll")
        );
        assert_eq!(library("nvidia/cu13/include/x86_64/cublas.h", true), None);
        assert_eq!(library("nvidia/cu13/lib/libcublas.so.13", true), None);
    }

    /// A small zip laid out as NVIDIA's wheels are, served over HTTP on this machine: fetched, checked, unpacked.
    #[test]
    fn a_wheel_is_fetched_checked_and_unpacked() {
        let mut zipped = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut zipped);
            let o: zip::write::SimpleFileOptions = Default::default();
            z.start_file(
                if cfg!(windows) {
                    "nvidia/cu13/bin/fake64_13.dll"
                } else {
                    "nvidia/cu13/lib/libfake.so.13"
                },
                o,
            )
            .unwrap();
            z.write_all(b"not really a library").unwrap();
            z.start_file("nvidia/cu13/include/fake.h", o).unwrap();
            z.write_all(b"// header").unwrap();
            z.finish().unwrap();
        }
        let bytes = zipped.into_inner();
        let hex: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        // (four requests: the whole fetch, the bad one, and a fetch stopped, then carried on)
        let url: &'static str = Box::leak(crate::download::serve(bytes.clone(), 4, true, None).into_boxed_str());

        let hash: &'static str = Box::leak(hex.into_boxed_str());
        let good: &'static [Wheel] = Box::leak(
            vec![Wheel {
                name: "Fake",
                url,
                size: bytes.len() as u64,
                sha256: hash,
            }]
            .into_boxed_slice(),
        );
        let dir = std::env::temp_dir().join(format!("pixelago-fetch-{}", std::process::id()));
        let dest = dir.join("cuda-13");
        let f = Fetch::start(dest.clone(), good);
        let end = loop {
            if let Some(r) = f.progress().result {
                break r;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(end, Ok(()));
        let kept = if cfg!(windows) {
            "fake64_13.dll"
        } else {
            "libfake.so.13"
        };
        assert_eq!(std::fs::read(dest.join(kept)).unwrap(), b"not really a library");
        assert!(!dest.join("fake.h").exists(), "only the libraries are kept");
        assert_eq!(f.progress().done, bytes.len() as u64);
        // a wrong checksum fails and leaves no folder behind
        let bad: &'static [Wheel] = Box::leak(
            vec![Wheel {
                name: "Fake",
                url,
                size: bytes.len() as u64,
                sha256: "00",
            }]
            .into_boxed_slice(),
        );
        let dest2 = dir.join("other");
        let f = Fetch::start(dest2.clone(), bad);
        let end = loop {
            if let Some(r) = f.progress().result {
                break r;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert!(end.is_err_and(|e| e.contains("checksum")));
        assert!(!dest2.exists());
        // stopped: what came stays in the work folder, and the next fetch carries on from it
        let dest3 = dir.join("third").join("cuda-13");
        let work = dir.join("third").join(".cuda-fetch");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("Fake.whl"), &bytes[..bytes.len() / 2]).unwrap();
        let f = Fetch::start(dest3.clone(), good);
        f.stop();
        let p = loop {
            let p = f.progress();
            if p.result.is_some() {
                break p;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        if p.result == Some(Ok(())) {
            // (it may finish before the stop is seen: then it is whole)
            assert!(dest3.join(kept).exists());
        } else {
            assert!(p.stopped, "{:?}", p.result);
            assert!(work.join("Fake.whl").exists(), "what came is kept");
            let f = Fetch::start(dest3.clone(), good);
            let end = loop {
                if let Some(r) = f.progress().result {
                    break r;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            assert_eq!(end, Ok(()));
            assert_eq!(std::fs::read(dest3.join(kept)).unwrap(), b"not really a library");
            assert!(!work.exists(), "the work folder goes once the libraries are in place");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
