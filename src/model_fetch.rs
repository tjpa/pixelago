//! Fetching model files into the engine's models folder (native, when the app knows that folder): one file at a
//! time, each into `<file>.part` beside where it goes (by `download`), then checked against its SHA-256 and renamed
//! into place, so a half-fetched file never looks like a model. A fetch cut short (stopped, the app closed, the
//! network gone) leaves its `.part`, and the next fetch of that file carries on from it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::download::{self, Phase, Rate, Want};

/// A file to fetch: where it goes inside the models folder, where it comes from, its size and its SHA-256.
#[derive(Clone, Debug)]
pub struct Item {
    pub file: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

impl Item {
    pub fn of(d: &pixelago_protocol::models::Download) -> Item {
        Item {
            file: d.file.into(),
            url: d.url(),
            size: d.size,
            sha256: d.sha256.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Waiting,
    Fetching,
    /// reading back what an earlier fetch left, to carry on from it
    Resuming,
    Done,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct FileProgress {
    pub file: String,
    pub done: u64,
    pub total: u64,
    pub state: State,
}

/// How the fetch is going.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub files: Vec<FileProgress>,
    /// bytes a second, lately
    pub rate: f64,
    /// every file has ended (fetched, failed or stopped)
    pub finished: bool,
}

/// A fetch under way.
pub struct Fetch {
    progress: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
}

impl Fetch {
    /// Starts fetching `items` into `dir` (on its own thread).
    pub fn start(dir: PathBuf, items: Vec<Item>) -> Fetch {
        let files = items
            .iter()
            .map(|i| FileProgress {
                file: i.file.clone(),
                done: 0,
                total: i.size,
                state: State::Waiting,
            })
            .collect();
        let progress = Arc::new(Mutex::new(Progress {
            files,
            ..Default::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (progress.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut rate = Rate::new();
            for (k, item) in items.iter().enumerate() {
                if s.load(Ordering::Relaxed) {
                    set(&p, |g| g.files[k].state = State::Failed("stopped".into()));
                    continue;
                }
                let end = fetch(&dir, item, k, &p, &s, &mut rate);
                set(&p, |g| {
                    g.files[k].state = end.map_or_else(State::Failed, |()| State::Done)
                });
            }
            set(&p, |g| {
                g.finished = true;
                g.rate = 0.0;
            });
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

/// `<file>.part`, beside where the file goes.
pub fn part_of(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

fn fetch(
    dir: &Path,
    item: &Item,
    k: usize,
    p: &Mutex<Progress>,
    stop: &AtomicBool,
    rate: &mut Rate,
) -> Result<(), String> {
    let name = item.file.rsplit('/').next().unwrap_or(&item.file).to_string();
    if !pixelago_protocol::plain_name(&item.file) {
        return Err(format!("{} is not a file name inside the models folder", item.file));
    }
    let dest = dir.join(&item.file);
    // (already there: put by hand, or by another fetch)
    if dest.is_file() {
        set(p, |g| g.files[k].done = item.size);
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let part = part_of(&dest);
    let want = Want {
        url: &item.url,
        size: Some(item.size),
        sha256: Some(&item.sha256),
    };
    let mut progress = |phase, done| {
        set(p, |g| {
            g.files[k].state = match phase {
                Phase::Resuming => State::Resuming,
                Phase::Fetching => State::Fetching,
            };
            g.files[k].done = done;
        })
    };
    let mut fetched = |n| {
        let r = rate.add(n);
        set(p, |g| g.rate = r);
    };
    download::download(want, &part, stop, &mut progress, &mut fetched).map_err(|e| match e {
        download::Error::Request(e) | download::Error::CutShort(e) => format!("{name}: {e}"),
        e if e.disk_full() => format!("the disk is full ({})", part.display()),
        download::Error::File(e) => format!("{}: {e}", part.display()),
        download::Error::Stopped => "stopped".into(),
        download::Error::TooLarge | download::Error::Mismatch => {
            format!("{name} did not arrive whole (its size or checksum is wrong); try again")
        }
    })?;
    std::fs::rename(&part, &dest).map_err(|e| format!("{}: {e}", dest.display()))
}

/// Bytes free on the disk holding `dir` (Linux: from `df`; elsewhere not known).
pub fn free_space(dir: &Path) -> Option<u64> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    // (the folder may not exist yet: its nearest existing parent)
    let at = dir.ancestors().find(|a| a.exists())?;
    let out = std::process::Command::new("df")
        .args(["-B1", "--output=avail"])
        .arg(at)
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).lines().nth(1)?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    use sha2::{Digest, Sha256};

    fn serve(body: Vec<u8>, n: usize) -> String {
        crate::download::serve(body, n, true, None)
    }

    fn wait(f: &Fetch) -> Progress {
        loop {
            let p = f.progress();
            if p.finished {
                return p;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn files_are_fetched_resumed_checked_and_put_in_place() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let hex: String = Sha256::digest(&body).iter().map(|b| format!("{b:02x}")).collect();
        let dir = std::env::temp_dir().join(format!("pixelago-models-{}", std::process::id()));
        let item = |file: &str, url: &str, sha: &str| Item {
            file: file.into(),
            url: url.into(),
            size: body.len() as u64,
            sha256: sha.into(),
        };
        // a whole fetch
        let url = serve(body.clone(), 1);
        let p = wait(&Fetch::start(dir.clone(), vec![item("vae/a.safetensors", &url, &hex)]));
        assert_eq!(p.files[0].state, State::Done);
        assert_eq!(std::fs::read(dir.join("vae/a.safetensors")).unwrap(), body);
        // carried on from a .part an earlier fetch left
        std::fs::write(dir.join("vae/b.safetensors.part"), &body[..123_456]).unwrap();
        let url = serve(body.clone(), 1);
        let p = wait(&Fetch::start(dir.clone(), vec![item("vae/b.safetensors", &url, &hex)]));
        assert_eq!(p.files[0].state, State::Done);
        assert_eq!(std::fs::read(dir.join("vae/b.safetensors")).unwrap(), body);
        assert!(!dir.join("vae/b.safetensors.part").exists());
        // a wrong checksum: refused, nothing left behind
        let url = serve(body.clone(), 1);
        let p = wait(&Fetch::start(
            dir.clone(),
            vec![item("vae/c.safetensors", &url, &"0".repeat(64))],
        ));
        assert!(matches!(&p.files[0].state, State::Failed(m) if m.contains("checksum")));
        assert!(!dir.join("vae/c.safetensors").exists() && !dir.join("vae/c.safetensors.part").exists());
        // a file already there is not fetched (no server needed); a name leaving the folder is refused
        let p = wait(&Fetch::start(
            dir.clone(),
            vec![
                item("vae/a.safetensors", "http://127.0.0.1:9/x", &hex),
                item("../x.safetensors", "http://127.0.0.1:9/x", &hex),
            ],
        ));
        assert_eq!(p.files[0].state, State::Done);
        assert!(matches!(&p.files[1].state, State::Failed(_)));
        let _ = std::fs::remove_dir_all(dir);
    }
}
