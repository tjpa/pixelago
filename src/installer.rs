//! Installing a newer Pixelago in place of this one (Linux: the AppImage, or the tarball's folder), and going back to
//! the one before. The package comes from a signed manifest (`update`), so its size and SHA-256 are trusted; it is
//! downloaded beside the installation (the same disk, so the swap is a rename), checked, and only then swapped in:
//! the current copy becomes the previous one (one kept, hidden beside it), the new one takes its place. The app then
//! restarts into it. Nothing is changed when a download is cut short or does not check.
//!
//! - An AppImage: the file in `$APPIMAGE`. The new one is named `pixelago-<version>-linux-x86_64.AppImage` if this one
//!   was named that way (else it keeps this one's name); the previous one is `.pixelago-previous.AppImage`.
//! - The tarball's folder (unpacked and run where it is, or installed by install.sh as `~/.local/share/pixelago/app`):
//!   the folder holding `usr/bin/pixelago`. The new folder takes its name, versioned if it was; the previous one is
//!   `.pixelago-previous` beside it.
//!
//! - Windows: the zip's folder (the one holding `pixelago.exe` and `engine\pixelago-server.exe`), staged and kept the
//!   same way. Windows does not let a running program's folder be renamed, so the swap (and going back) waits until
//!   the app has quit: it writes what to do into `update-pending.json` beside the settings and, as it quits, starts a
//!   copy of itself from the temporary folder with `--pixelago-apply` (`apply_pending`), which renames the folders
//!   once they are free, then starts the new version if a restart was asked for. A swap that cannot be made leaves
//!   the version in use as it was, and its reason in `update-error.txt` for the next start to show.
//!
//! A build run from its build folder is not an installation: it can only offer the download.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::download::{self, Want};
use crate::update::Package;

/// How this copy of Pixelago is installed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Install {
    /// an AppImage file
    AppImage(PathBuf),
    /// the tarball's folder (the one holding `usr/`), or on Windows the zip's (holding `pixelago.exe`)
    Folder(PathBuf),
}

/// Whether the swap waits until the app has quit (Windows: a running program's folder cannot be renamed).
pub const DEFERRED: bool = cfg!(windows);

/// This copy's installation, if it is one the app can replace.
pub fn installation() -> Option<Install> {
    if cfg!(windows) {
        let exe = std::env::current_exe().ok()?;
        let root = exe.parent()?.to_path_buf();
        let named = exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("pixelago.exe"));
        return (named && root.join("engine").join("pixelago-server.exe").is_file()).then_some(Install::Folder(root));
    }
    if let Some(p) = appimage() {
        return Some(Install::AppImage(p));
    }
    // (current_exe is the program itself, a link in ~/.local/bin followed)
    let exe = std::env::current_exe().ok()?;
    let root = exe.parent()?.parent()?.parent()?.to_path_buf();
    (exe.ends_with("usr/bin/pixelago") && root.join("usr/lib/pixelago/engine/pixelago-server").is_file())
        .then_some(Install::Folder(root))
}

/// The AppImage this program runs from, if it runs from one. `$APPIMAGE` alone does not say so: every program started
/// from inside an AppImage (a terminal or an editor packaged as one) inherits it, and it then names that AppImage,
/// which is not ours to replace. The runtime also sets `$APPDIR`, the folder it mounted the AppImage's files at: this
/// program runs from the AppImage only if it is one of those files.
pub fn appimage() -> Option<PathBuf> {
    appimage_of(
        &PathBuf::from(std::env::var_os("APPIMAGE")?),
        &PathBuf::from(std::env::var_os("APPDIR")?),
        &std::env::current_exe().ok()?,
    )
}

fn appimage_of(appimage: &Path, appdir: &Path, exe: &Path) -> Option<PathBuf> {
    // (the program's own path has its links followed; the mount folder's may not)
    let inside = |dir: &Path| !dir.as_os_str().is_empty() && exe.starts_with(dir);
    (inside(appdir) || appdir.canonicalize().is_ok_and(|d| inside(&d))).then(|| appimage.to_path_buf())
}

impl Install {
    /// The path the installation lives at.
    pub fn path(&self) -> &Path {
        match self {
            Install::AppImage(p) | Install::Folder(p) => p,
        }
    }

    /// The folder new files are put in before the swap (beside the installation).
    fn dir(&self) -> PathBuf {
        self.path()
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    }

    /// Where the previous version is kept.
    fn previous(&self) -> PathBuf {
        self.dir().join(match self {
            Install::AppImage(_) => ".pixelago-previous.AppImage",
            Install::Folder(_) => ".pixelago-previous",
        })
    }

    /// The program to start for the installation at `at`.
    fn program(&self, at: &Path) -> PathBuf {
        match self {
            Install::AppImage(_) => at.to_path_buf(),
            Install::Folder(_) if cfg!(windows) => at.join("pixelago.exe"),
            Install::Folder(_) => at.join("usr/bin/pixelago"),
        }
    }
}

/// The name the new version takes: versioned like this one's (`pixelago-<v>-linux-x86_64`, then the AppImage's
/// extension, or `pixelago-<v>-windows-x86_64`), or this one's own.
pub fn new_name(current: &str, version: &str) -> String {
    let (stem, ext) = match current.strip_suffix(".AppImage") {
        Some(s) => (s, ".AppImage"),
        None => (current, ""),
    };
    let numbers = |v: &str| {
        v.split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    };
    let rest = stem.strip_prefix("pixelago-");
    for system in ["-linux-x86_64", "-windows-x86_64"] {
        if rest.and_then(|r| r.strip_suffix(system)).is_some_and(numbers) {
            return format!("pixelago-{version}{system}{ext}");
        }
    }
    current.to_string()
}

/// What was installed last and what it replaced (`update.json` beside the settings): for going back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// the installation now in use, and its version
    pub current: PathBuf,
    pub version: String,
    /// the previous version kept beside it, and the path it had
    pub previous: PathBuf,
    pub previous_version: String,
    pub previous_path: PathBuf,
}

fn record_path() -> PathBuf {
    crate::settings::dir().join("update.json")
}

/// The record of the last install, if there is one and its previous version is still there.
pub fn record() -> Option<Record> {
    record_in(&record_path())
}

fn record_in(p: &Path) -> Option<Record> {
    let r: Record = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    r.previous.exists().then_some(r)
}

fn save_record(p: &Path, r: &Record) -> Result<(), String> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(p, serde_json::to_string_pretty(r).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", p.display()))
}

/// How a download is going.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    /// set when it ends: the new version staged (ready to swap in), or why it failed
    pub result: Option<Result<PathBuf, String>>,
}

/// A download under way (on its own thread).
pub struct Download {
    progress: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
}

impl Download {
    /// Downloads `pkg` beside `inst`, checks it, and stages it (the AppImage made runnable, the tarball unpacked).
    pub fn start(inst: Install, pkg: Package, version: String) -> Download {
        let progress = Arc::new(Mutex::new(Progress {
            total: pkg.size,
            ..Default::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (progress.clone(), stop.clone());
        std::thread::spawn(move || {
            let r = stage(&inst, &pkg, &version, &p, &s);
            p.lock().unwrap().result = Some(r);
        });
        Download { progress, stop }
    }

    pub fn progress(&self) -> Progress {
        self.progress.lock().unwrap().clone()
    }

    /// Stops after the current read; what came stays, and the next Install of this version carries on from it.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn stage(
    inst: &Install,
    pkg: &Package,
    version: &str,
    p: &Mutex<Progress>,
    stop: &AtomicBool,
) -> Result<PathBuf, String> {
    let dir = inst.dir();
    let part = dir.join(format!(".pixelago-{version}.download"));
    // (a download cut short or stopped stays, for the next Install of this version to carry on from; the other
    // versions' are let go)
    remove_other_downloads(&dir, &part);
    let r = download(pkg, &part, p, stop).and_then(|_| match inst {
        Install::AppImage(_) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755))
                    .map_err(|e| format!("{}: {e}", part.display()))?;
            }
            Ok(part.clone())
        }
        Install::Folder(_) if cfg!(windows) => unzip(&part, &dir, version),
        Install::Folder(_) => unpack(&part, &dir, version),
    });
    if (r.is_err() && !resumable(&part, pkg)) || (r.is_ok() && matches!(inst, Install::Folder(_))) {
        let _ = std::fs::remove_file(&part);
    }
    r
}

/// A download left in `part` that a next try can carry on from: shorter than the package (a whole one that failed
/// to unpack is not).
fn resumable(part: &Path, pkg: &Package) -> bool {
    std::fs::metadata(part).is_ok_and(|m| m.len() < pkg.size)
}

/// Removes the `.pixelago-<version>.download` files in `dir` other than `keep` (downloads of other versions cut
/// short).
fn remove_other_downloads(dir: &Path, keep: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with(".pixelago-") && name.ends_with(".download") && e.path() != keep {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Downloads `pkg` to `to` (carrying on from what is there), checking its size and SHA-256 against the signed
/// manifest's.
fn download(pkg: &Package, to: &Path, p: &Mutex<Progress>, stop: &AtomicBool) -> Result<(), String> {
    let cannot = |e: &dyn std::fmt::Display| format!("cannot write beside the installation ({}: {e})", to.display());
    let want = Want {
        url: &pkg.url,
        size: Some(pkg.size),
        sha256: Some(&pkg.sha256),
    };
    let mut progress = |_, done| p.lock().unwrap().done = done;
    download::download(want, to, stop, &mut progress, &mut |_| {}).map_err(|e| match e {
        download::Error::Request(e) => format!("the download failed ({e})"),
        download::Error::CutShort(e) => format!("the download was cut short ({e})"),
        download::Error::File(e) => cannot(&e),
        download::Error::Stopped => "the download was stopped; Install carries on from where it stopped".into(),
        download::Error::TooLarge => "the download is larger than the release says".into(),
        download::Error::Mismatch => {
            "the download did not arrive whole (its size or checksum is wrong); try again".into()
        }
    })
}

/// Unpacks the tarball at `tgz` into `dir` (with the system's tar), answering the package's folder (the one holding
/// `usr/bin/pixelago`), named `.pixelago-<version>.new`.
fn unpack(tgz: &Path, dir: &Path, version: &str) -> Result<PathBuf, String> {
    let tmp = dir.join(format!(".pixelago-{version}.unpack"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let ok = std::process::Command::new("tar")
        .arg("xzf")
        .arg(tgz)
        .arg("-C")
        .arg(&tmp)
        .status()
        .map_err(|e| format!("cannot run tar ({e})"))?
        .success();
    let top = std::fs::read_dir(&tmp).ok().and_then(|rd| {
        rd.flatten()
            .map(|e| e.path())
            .find(|p| p.join("usr/bin/pixelago").is_file())
    });
    let r = match (ok, top) {
        (true, Some(top)) => {
            let new = dir.join(format!(".pixelago-{version}.new"));
            let _ = std::fs::remove_dir_all(&new);
            std::fs::rename(&top, &new)
                .map_err(|e| format!("{}: {e}", new.display()))
                .map(|_| new)
        }
        _ => Err("the package could not be unpacked".into()),
    };
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

/// Unpacks the zip at `zip` into `dir`, answering the package's folder (the one holding `pixelago.exe` and
/// `engine/pixelago-server.exe`), named `.pixelago-<version>.new`. An entry whose name would reach outside the folder
/// fails the whole unpack.
fn unzip(zip: &Path, dir: &Path, version: &str) -> Result<PathBuf, String> {
    let tmp = dir.join(format!(".pixelago-{version}.unpack"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let r = unzip_into(zip, &tmp).and_then(|()| {
        let top = std::fs::read_dir(&tmp)
            .ok()
            .and_then(|rd| {
                rd.flatten().map(|e| e.path()).find(|p| {
                    p.join("pixelago.exe").is_file() && p.join("engine").join("pixelago-server.exe").is_file()
                })
            })
            .ok_or("the package holds no Pixelago folder")?;
        let new = dir.join(format!(".pixelago-{version}.new"));
        let _ = std::fs::remove_dir_all(&new);
        std::fs::rename(&top, &new)
            .map_err(|e| format!("{}: {e}", new.display()))
            .map(|_| new)
    });
    let _ = std::fs::remove_dir_all(&tmp);
    r.map_err(|e| format!("the package could not be unpacked ({e})"))
}

fn unzip_into(zip: &Path, to: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        let name = e.name().map_err(|e| e.to_string())?.replace('\\', "/");
        let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
        if name.starts_with('/') || parts.iter().any(|p| *p == ".." || *p == "." || p.contains(':')) {
            return Err(format!("an entry named {name}"));
        }
        let path = parts.iter().fold(to.to_path_buf(), |p, s| p.join(s));
        if name.ends_with('/') {
            std::fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            continue;
        }
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        let mut out = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        std::io::copy(&mut e, &mut out).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// A rename that, while the app quits (Windows: its folder stays in use for a moment, and the engine's, and a virus
/// scanner may hold a file), tries again for up to a minute.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(if DEFERRED { 60 } else { 0 });
    loop {
        match std::fs::rename(from, to) {
            Err(e) if std::time::Instant::now() < until && from.exists() => {
                let _ = e;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            r => return r,
        }
    }
}

/// Removes the previous version kept at `p` (a folder or a file), trying again as `rename` does.
fn remove(p: &Path) -> std::io::Result<()> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(if DEFERRED { 60 } else { 0 });
    loop {
        let r = if p.is_dir() {
            std::fs::remove_dir_all(p)
        } else {
            std::fs::remove_file(p)
        };
        match r {
            Err(_) if std::time::Instant::now() < until && p.exists() => {
                std::thread::sleep(std::time::Duration::from_millis(250))
            }
            r => return r,
        }
    }
}

/// Swaps the staged new version in for `inst`: the current copy becomes the previous one (replacing any kept before),
/// the new one takes its (versioned) name. Answers the new installation's program to start.
pub fn swap(inst: &Install, staged: &Path, version: &str, current_version: &str) -> Result<PathBuf, String> {
    swap_with(inst, staged, version, current_version, &record_path())
}

fn swap_with(
    inst: &Install,
    staged: &Path,
    version: &str,
    current_version: &str,
    rec: &Path,
) -> Result<PathBuf, String> {
    let cur = inst.path();
    let name = cur
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or("the installation has no name")?;
    let new = inst.dir().join(new_name(&name, version));
    let prev = inst.previous();
    // (before the previous version is let go: an installation that is not where it was, or is itself the previous
    // one, as this program's is once an update has been put in place and it has not restarted, is not swapped)
    if cur == prev || !cur.exists() {
        return Err(format!(
            "{} is no longer the installation in use; restart Pixelago and install again",
            cur.display()
        ));
    }
    if prev.exists() {
        remove(&prev).map_err(|e| format!("{}: {e}", prev.display()))?;
    }
    // (a running AppImage or program keeps running from the moved file)
    rename(cur, &prev).map_err(|e| format!("cannot move {} aside ({e})", cur.display()))?;
    if let Err(e) = rename(staged, &new) {
        let _ = rename(&prev, cur);
        return Err(format!("cannot put the new version in place ({e})"));
    }
    save_record(
        rec,
        &Record {
            current: new.clone(),
            version: version.into(),
            previous: prev,
            previous_version: current_version.into(),
            previous_path: cur.to_path_buf(),
        },
    )?;
    Ok(inst.program(&new))
}

/// Goes back to the previous version in `r`: it takes its old place again, and the version now in use becomes the
/// previous one (so going back can be undone). Answers its program to start.
pub fn go_back(inst: &Install, r: &Record) -> Result<PathBuf, String> {
    go_back_with(inst, r, &record_path())
}

fn go_back_with(inst: &Install, r: &Record, rec: &Path) -> Result<PathBuf, String> {
    let hold = inst.dir().join(".pixelago-going-back");
    if hold.exists() {
        remove(&hold).map_err(|e| format!("{}: {e}", hold.display()))?;
    }
    rename(&r.current, &hold).map_err(|e| format!("cannot move {} aside ({e})", r.current.display()))?;
    if let Err(e) = rename(&r.previous, &r.previous_path) {
        let _ = rename(&hold, &r.current);
        return Err(format!("cannot put the previous version back ({e})"));
    }
    rename(&hold, &r.previous).map_err(|e| format!("{}: {e}", r.previous.display()))?;
    save_record(
        rec,
        &Record {
            current: r.previous_path.clone(),
            version: r.previous_version.clone(),
            previous: r.previous.clone(),
            previous_version: r.version.clone(),
            previous_path: r.current.clone(),
        },
    )?;
    Ok(inst.program(&r.previous_path))
}

/// Starts `program` with this run's arguments (an engine address), apart from this process.
pub fn launch(program: &Path) -> Result<(), String> {
    launch_with(program, std::env::args().skip(1).collect())
}

fn launch_with(program: &Path, args: Vec<String>) -> Result<(), String> {
    let mut c = std::process::Command::new(program);
    c.args(args);
    // (not from inside an installation: a folder a process works in cannot be renamed on Windows)
    if let Some(d) = program.parent() {
        c.current_dir(d);
    }
    // the new version starts with only its standard handles: this one's others (an AppImage runtime's mount folder and
    // the pipe it waits on, GPU devices) would keep the old AppImage mounted and its runtime running until it quits
    #[cfg(unix)]
    unsafe {
        use std::os::unix::process::CommandExt;
        c.pre_exec(|| {
            // marked close-on-exec rather than closed: they go as the program starts, and the pipe std reports a
            // failed exec through still works until then (close_range's flag needs Linux 5.11; before that, fcntl on
            // each up to a generous limit; both are async-signal-safe)
            #[cfg(target_os = "linux")]
            if libc::close_range(3, libc::c_uint::MAX, libc::CLOSE_RANGE_CLOEXEC as libc::c_int) == 0 {
                return Ok(());
            }
            for fd in 3..4096 {
                let flags = libc::fcntl(fd, libc::F_GETFD);
                if flags >= 0 {
                    libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
                }
            }
            Ok(())
        });
    }
    // (the new AppImage's runtime sets its own; the old one's would point at this one)
    for v in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
        c.env_remove(v);
    }
    c.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    c.spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot start {} ({e})", program.display()))
}

/// What waits for the app to quit (Windows): a swap or a going back, then whether to start the result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Op {
    /// the staged new version in place of `inst`
    Swap {
        inst: Install,
        staged: PathBuf,
        version: String,
        current_version: String,
    },
    /// back to the version kept in the record
    Back { inst: Install, record: Record },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    pub op: Op,
    /// start the result once it is in place (a restart), with these arguments
    pub start: bool,
    pub args: Vec<String>,
}

/// The argument that makes a copy of the app apply `update-pending.json` instead of opening its window.
pub const APPLY: &str = "--pixelago-apply";

fn pending_path() -> PathBuf {
    crate::settings::dir().join("update-pending.json")
}

fn error_path() -> PathBuf {
    crate::settings::dir().join("update-error.txt")
}

/// The swap or going back waiting for the app to quit, if any.
pub fn pending() -> Option<Pending> {
    serde_json::from_str(&std::fs::read_to_string(pending_path()).ok()?).ok()
}

fn save_pending(p: &Path, op: Op) -> Result<(), String> {
    let pend = Pending {
        op,
        start: false,
        args: std::env::args().skip(1).collect(),
    };
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(p, serde_json::to_string_pretty(&pend).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", p.display()))
}

/// The program the installation will have once `op` is done.
fn program_after(op: &Op) -> PathBuf {
    match op {
        Op::Swap { inst, version, .. } => {
            let name = inst
                .path()
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            inst.program(&inst.dir().join(new_name(&name, version)))
        }
        Op::Back { inst, record } => inst.program(&record.previous_path),
    }
}

/// The swap of `swap`, left for when the app quits (Windows): answers the program the new version will have.
pub fn defer_swap(inst: &Install, staged: &Path, version: &str, current_version: &str) -> Result<PathBuf, String> {
    let op = Op::Swap {
        inst: inst.clone(),
        staged: staged.to_path_buf(),
        version: version.into(),
        current_version: current_version.into(),
    };
    save_pending(&pending_path(), op.clone())?;
    Ok(program_after(&op))
}

/// Going back (`go_back`), left for when the app quits (Windows); it replaces a staged swap, whose folder is removed.
pub fn defer_back(inst: &Install, r: &Record) -> Result<PathBuf, String> {
    if let Some(Pending {
        op: Op::Swap { staged, .. },
        ..
    }) = pending()
    {
        let _ = std::fs::remove_dir_all(staged);
    }
    let op = Op::Back {
        inst: inst.clone(),
        record: r.clone(),
    };
    save_pending(&pending_path(), op.clone())?;
    Ok(program_after(&op))
}

static SPAWNED: AtomicBool = AtomicBool::new(false);

/// As the app quits: a copy of it, from the temporary folder, applies what is pending once this process is gone
/// (and starts the result if `start`). Nothing happens when nothing is pending, or once it has been started.
pub fn apply_after_exit(start: bool) -> Result<(), String> {
    let Some(mut p) = pending() else { return Ok(()) };
    if SPAWNED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    p.start = start;
    let path = pending_path();
    std::fs::write(&path, serde_json::to_string_pretty(&p).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let tmp = std::env::temp_dir();
    let helper = tmp.join(format!(
        "pixelago-update-{}{}",
        std::process::id(),
        std::env::consts::EXE_SUFFIX
    ));
    std::fs::copy(&exe, &helper).map_err(|e| format!("{}: {e}", helper.display()))?;
    std::process::Command::new(&helper)
        .arg(APPLY)
        .arg(&path)
        .current_dir(&tmp)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            SPAWNED.store(false, Ordering::SeqCst);
            format!("cannot start the update ({e})")
        })
}

/// `--pixelago-apply <pending file>`: does what the file says, once the app that wrote it has let go of its folders,
/// then starts the result if asked (the version in use if the swap failed). A failure's reason goes to
/// `update-error.txt`.
pub fn apply_pending(file: &Path) {
    let Some(p) = std::fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<Pending>(&t).ok())
    else {
        return;
    };
    let _ = std::fs::remove_file(file);
    let rec = file.with_file_name("update.json");
    let (r, fallback) = match &p.op {
        Op::Swap {
            inst,
            staged,
            version,
            current_version,
        } => (
            swap_with(inst, staged, version, current_version, &rec),
            inst.program(inst.path()),
        ),
        Op::Back { inst, record } => (go_back_with(inst, record, &rec), inst.program(&record.current)),
    };
    let program = match r {
        Ok(program) => program,
        Err(e) => {
            let e =
                format!("{e}. The version in use was kept: close anything using Pixelago's folder, then install again");
            let _ = std::fs::write(file.with_file_name("update-error.txt"), &e);
            fallback
        }
    };
    if p.start {
        let _ = launch_with(&program, p.args);
    }
}

/// At start: removes the helper copies earlier updates left in the temporary folder, and answers why the last update
/// failed (once), if it did.
pub fn startup() -> Option<String> {
    if let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("pixelago-update-") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    // (a going back that did not happen is not offered again; a staged swap is, while its folder is there)
    match pending() {
        Some(Pending {
            op: Op::Back { .. }, ..
        }) => {
            let _ = std::fs::remove_file(pending_path());
        }
        Some(Pending {
            op: Op::Swap { staged, .. },
            ..
        }) if !staged.exists() => {
            let _ = std::fs::remove_file(pending_path());
        }
        _ => {}
    }
    let e = std::fs::read_to_string(error_path()).ok()?;
    let _ = std::fs::remove_file(error_path());
    Some(e)
}

/// A staged swap waiting for a quit (Windows), as the program it will start and its version.
pub fn waiting() -> Option<(PathBuf, String)> {
    let p = pending()?;
    match &p.op {
        Op::Swap { version, .. } => Some((program_after(&p.op), version.clone())),
        Op::Back { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_version_is_named_like_this_one() {
        assert_eq!(
            new_name("pixelago-0.2.1-linux-x86_64.AppImage", "0.3.0"),
            "pixelago-0.3.0-linux-x86_64.AppImage"
        );
        assert_eq!(
            new_name("pixelago-0.2.1-linux-x86_64", "0.3.0"),
            "pixelago-0.3.0-linux-x86_64"
        );
        assert_eq!(new_name("Pixelago.AppImage", "0.3.0"), "Pixelago.AppImage");
        assert_eq!(new_name("app", "0.3.0"), "app");
        assert_eq!(
            new_name("pixelago-0.2.6-windows-x86_64", "0.2.7"),
            "pixelago-0.2.7-windows-x86_64"
        );
        assert_eq!(new_name("Pixelago", "0.2.7"), "Pixelago");
        assert_eq!(
            new_name("pixelago-mine-linux-x86_64.AppImage", "0.3.0"),
            "pixelago-mine-linux-x86_64.AppImage"
        );
    }

    /// `$APPIMAGE` inherited from another program's AppImage (Pixelago started from a terminal packaged as one) is
    /// not this installation: only a program among the files the runtime mounted is run from the AppImage.
    #[test]
    fn an_inherited_appimage_is_not_this_installation() {
        let ours = Path::new("/home/u/Apps/pixelago-0.2.1-linux-x86_64.AppImage");
        let mount = Path::new("/tmp/.mount_pixelaXyZ");
        assert_eq!(
            appimage_of(ours, mount, &mount.join("usr/bin/pixelago")),
            Some(ours.to_path_buf())
        );
        let theirs = Path::new("/home/u/Apps/Terminal.AppImage");
        let their_mount = Path::new("/tmp/.mount_TermiAbC");
        for exe in [
            "/home/u/.local/share/pixelago/app/usr/bin/pixelago",
            "/home/u/Projects/pixelago-frontend/target/release/pixelago-frontend",
            "/tmp/.mount_TermiAbCd/usr/bin/pixelago",
        ] {
            assert_eq!(appimage_of(theirs, their_mount, Path::new(exe)), None, "{exe}");
        }
        assert_eq!(appimage_of(theirs, Path::new(""), Path::new("/usr/bin/pixelago")), None);
    }

    /// An AppImage swapped for a new one and back: names, the previous copy, and the record.
    /// An AppImage update staged by the shared downloader: carried on from what an earlier try left, checked, made
    /// runnable; another version's leftover download let go.
    #[test]
    fn an_update_download_carries_on_and_is_staged() {
        use sha2::{Digest, Sha256};
        let d = std::env::temp_dir().join(format!("pixelago-stage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let body: Vec<u8> = (0..400_000u32).map(|i| (i % 253) as u8).collect();
        let pkg = Package {
            url: crate::download::serve(body.clone(), 1, true, None),
            size: body.len() as u64,
            sha256: Sha256::digest(&body).iter().map(|b| format!("{b:02x}")).collect(),
        };
        std::fs::write(d.join(".pixelago-9.0.0.download"), &body[..150_000]).unwrap();
        std::fs::write(d.join(".pixelago-8.0.0.download"), b"old").unwrap();
        let inst = Install::AppImage(d.join("pixelago.AppImage"));
        let p = Mutex::new(Progress::default());
        let staged = stage(&inst, &pkg, "9.0.0", &p, &AtomicBool::new(false)).unwrap();
        assert_eq!(staged, d.join(".pixelago-9.0.0.download"));
        assert_eq!(std::fs::read(&staged).unwrap(), body);
        assert_eq!(p.lock().unwrap().done, body.len() as u64);
        assert!(!d.join(".pixelago-8.0.0.download").exists());
        // stopped before anything came: an error, and nothing changed
        std::fs::remove_file(&staged).unwrap();
        std::fs::write(&staged, &body[..1000]).unwrap();
        assert!(stage(&inst, &pkg, "9.0.0", &p, &AtomicBool::new(true)).is_err_and(|e| e.contains("stopped")));
        assert_eq!(
            std::fs::metadata(&staged).unwrap().len(),
            1000,
            "kept, to carry on from"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn swap_and_go_back() {
        let d = std::env::temp_dir().join(format!("pixelago-installer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let rec = d.join("update.json");
        let cur = d.join("pixelago-0.2.1-linux-x86_64.AppImage");
        std::fs::write(&cur, b"old").unwrap();
        let staged = d.join(".pixelago-0.3.0.download");
        std::fs::write(&staged, b"new").unwrap();
        let inst = Install::AppImage(cur.clone());
        let prog = swap_with(&inst, &staged, "0.3.0", "0.2.1", &rec).unwrap();
        let new = d.join("pixelago-0.3.0-linux-x86_64.AppImage");
        assert_eq!(prog, new);
        assert_eq!(std::fs::read(&new).unwrap(), b"new");
        assert_eq!(std::fs::read(d.join(".pixelago-previous.AppImage")).unwrap(), b"old");
        assert!(!cur.exists() && !staged.exists());
        let r = record_in(&rec).unwrap();
        assert_eq!((r.version.as_str(), r.previous_version.as_str()), ("0.3.0", "0.2.1"));
        // a second swap from the program still running (its installation moved aside by the first): refused, and the
        // previous version it runs from is still there
        let again = d.join(".pixelago-0.4.0.download");
        std::fs::write(&again, b"newer").unwrap();
        assert!(swap_with(&inst, &again, "0.4.0", "0.2.1", &rec).is_err());
        let moved = Install::AppImage(d.join(".pixelago-previous.AppImage"));
        assert!(swap_with(&moved, &again, "0.4.0", "0.2.1", &rec).is_err());
        assert_eq!(std::fs::read(d.join(".pixelago-previous.AppImage")).unwrap(), b"old");
        assert_eq!(std::fs::read(&new).unwrap(), b"new");
        std::fs::remove_file(&again).unwrap();
        // back to 0.2.1: under its old name, with 0.3.0 kept as the previous one
        let inst = Install::AppImage(new.clone());
        assert_eq!(go_back_with(&inst, &r, &rec).unwrap(), cur);
        assert_eq!(std::fs::read(&cur).unwrap(), b"old");
        assert_eq!(std::fs::read(d.join(".pixelago-previous.AppImage")).unwrap(), b"new");
        assert!(!new.exists());
        let r = record_in(&rec).unwrap();
        assert_eq!(
            (r.version.as_str(), r.previous_version.as_str(), r.previous_path.clone()),
            ("0.2.1", "0.3.0", new)
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A swap left for later (Windows' way) and applied from the pending file, then going back the same way.
    #[test]
    fn a_pending_swap_is_applied() {
        let d = std::env::temp_dir().join(format!("pixelago-pending-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let cur = d.join("Pixelago");
        std::fs::create_dir_all(cur.join("engine")).unwrap();
        std::fs::write(cur.join("v"), b"old").unwrap();
        let staged = d.join(".pixelago-0.3.0.new");
        std::fs::create_dir_all(&staged).unwrap();
        std::fs::write(staged.join("v"), b"new").unwrap();
        let inst = Install::Folder(cur.clone());
        let file = d.join("update-pending.json");
        let op = Op::Swap {
            inst: inst.clone(),
            staged,
            version: "0.3.0".into(),
            current_version: "0.2.6".into(),
        };
        save_pending(&file, op.clone()).unwrap();
        apply_pending(&file);
        assert!(!file.exists());
        assert_eq!(std::fs::read(cur.join("v")).unwrap(), b"new");
        assert_eq!(std::fs::read(d.join(".pixelago-previous/v")).unwrap(), b"old");
        let r = record_in(&d.join("update.json")).unwrap();
        assert_eq!((r.version.as_str(), r.previous_version.as_str()), ("0.3.0", "0.2.6"));
        // back, the same way
        save_pending(&file, Op::Back { inst, record: r }).unwrap();
        apply_pending(&file);
        assert_eq!(std::fs::read(cur.join("v")).unwrap(), b"old");
        assert_eq!(std::fs::read(d.join(".pixelago-previous/v")).unwrap(), b"new");
        assert!(!d.join("update-error.txt").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The Windows zip's folder is found inside the package; an entry reaching outside it is refused.
    #[test]
    fn a_zip_is_unpacked_safely() {
        use std::io::Write as _;
        let d = std::env::temp_dir().join(format!("pixelago-unzip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let make = |name: &str, entries: &[&str]| {
            let p = d.join(name);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            let o: zip::write::SimpleFileOptions = Default::default();
            for e in entries {
                z.start_file(*e, o).unwrap();
                z.write_all(b"x").unwrap();
            }
            z.finish().unwrap();
            p
        };
        let good = make(
            "good.zip",
            &[
                "Pixelago/pixelago.exe",
                "Pixelago/engine/pixelago-server.exe",
                "Pixelago/web/index.html",
            ],
        );
        let new = unzip(&good, &d, "0.3.0").unwrap();
        assert_eq!(new, d.join(".pixelago-0.3.0.new"));
        assert!(new.join("web/index.html").is_file() && new.join("engine/pixelago-server.exe").is_file());
        let bad = make("bad.zip", &["Pixelago/pixelago.exe", "Pixelago/../../escaped"]);
        assert!(unzip(&bad, &d, "0.3.1").is_err());
        assert!(!d.join("escaped").exists() && !std::env::temp_dir().join("escaped").exists());
        let none = make("none.zip", &["other/readme.txt"]);
        assert!(unzip(&none, &d, "0.3.2").is_err());
        assert!(!d.join(".pixelago-0.3.2.unpack").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A restart hands the new version none of this process's handles but the standard three (an inherited one kept an
    /// old AppImage mounted, and its runtime running).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_restart_inherits_no_handles() {
        let d = std::env::temp_dir().join(format!("pixelago-fds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // a handle that would be inherited (std opens its own close-on-exec)
        let f = std::fs::File::open(&d).unwrap();
        let fd = unsafe { libc::fcntl(std::os::fd::AsRawFd::as_raw_fd(&f), libc::F_DUPFD, 40) };
        assert!(fd >= 40);
        unsafe { libc::fcntl(fd, libc::F_SETFD, 0) };
        let out = d.join("fds");
        launch_with(
            std::path::Path::new("/bin/sh"),
            vec![
                "-c".into(),
                format!("ls /proc/$$/fd > {}.part && mv {0}.part {0}", out.display()),
            ],
        )
        .unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !out.exists() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let fds: Vec<String> = std::fs::read_to_string(&out)
            .unwrap()
            .split_whitespace()
            .map(String::from)
            .collect();
        unsafe { libc::close(fd) };
        // (the shell's own: 0, 1, 2, and at most one where it keeps stdout while it redirects it; not ours)
        assert!(!fds.contains(&fd.to_string()), "inherited {fd}: {fds:?}");
        assert!(
            fds.iter().filter(|n| n.parse::<i32>().is_ok_and(|n| n > 2)).count() <= 1,
            "{fds:?}"
        );
        // a program that cannot start is still an error
        assert!(launch_with(std::path::Path::new("/nonexistent/pixelago"), vec![]).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
