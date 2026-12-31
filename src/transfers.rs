//! Large files to and from the engine (protocol 17), a piece (`PIECE`, 8 MiB) at a time.
//!
//! A put sends `PutFile` and is answered where to carry on (what an earlier, cut-off put of the same file left); then
//! each piece goes as `PutChunk` and its bytes, with its SHA-256, and the next is sent once the engine has answered
//! the last (`PutAt`), so a slow link never queues more than a piece and the bar is true. Pieces are read and hashed
//! off the frame (natively on a thread, from the file; in the browser from its `File`, a slice at a time, so a model is
//! never held whole), the next one while the engine writes the last.
//!
//! A get asks `GetFile` for a piece at a time, from where it has got to, and writes each as it comes: natively into a
//! hidden `.name.part` beside where it goes, renamed into place when whole; in the browser kept, then given to it to
//! save.
//!
//! A put for a node (`put_for`) goes under the file's own name, or another beside it where a different file has that one:
//! the engine says which (protocol 28), and that it has nothing to send if the file is there already.
//!
//! A file got to be played (`play`) goes the same way, and is handed to the app instead of saved.
//!
//! A transfer cut off by a lost connection waits and carries on when the app is connected again; one stopped carries
//! on when resumed; a refused one says why, and may be tried again.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use pixelago_protocol::{ClientMsg, ENDS, PIECE};

use crate::conn::Conn;

/// Where a put's bytes come from.
#[derive(Clone)]
pub enum Source {
    /// held whole (a file dropped on the canvas)
    Bytes(Arc<Vec<u8>>),
    #[cfg(not(target_arch = "wasm32"))]
    Path(std::path::PathBuf),
    /// a file chosen in the browser, by its number (`webfile::pick_blobs`)
    #[cfg(target_arch = "wasm32")]
    Blob(u32),
}

/// Where a get's bytes go.
pub enum Sink {
    /// written into a hidden part beside `to` as they come, then renamed to `to` (a free name beside it if `free`
    /// and `to` is taken)
    #[cfg(not(target_arch = "wasm32"))]
    Path {
        to: std::path::PathBuf,
        free: bool,
        file: Option<std::fs::File>,
    },
    /// kept, then given to the browser to save
    #[cfg(target_arch = "wasm32")]
    Memory(Vec<u8>),
}

pub enum Way {
    Put(Source),
    Get(Sink),
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Running,
    /// stopped by the person
    Paused,
    /// the connection was lost: carries on when it is back
    Waiting,
    Failed(String),
}

/// Seconds after which a piece asked for and not come is asked for again.
const ASK_AGAIN: f64 = 30.0;

/// Pieces read and hashed: each one's offset, and its bytes and SHA-256 (hex) or why it could not be read.
type Read = Arc<Mutex<Vec<(u64, Result<(Vec<u8>, String), String>)>>>;

pub struct Transfer {
    pub id: u32,
    pub root: String,
    pub path: String,
    pub size: u64,
    /// the bytes the engine has (a put) or this app has (a get)
    pub done: u64,
    pub way: Way,
    pub state: State,
    /// got to be played, not kept
    pub play: bool,
    /// (a put for nodes) the SHA-256 of its beginning and its end, by which the engine knows it
    ends: Option<[String; 2]>,
    /// (such a put) the engine has said what it is called there: until then `path` is the name wished for
    named: bool,
    /// the nodes that load it once it is there, each by its tab and its number
    pub nodes: Vec<(u64, u32)>,
    /// the message whose answer is awaited, and when it was sent
    asked: Option<u64>,
    asked_at: f64,
    /// (a put) the engine has said where to carry on since it was started or resumed
    synced: bool,
    /// (a put) the offset of the piece being read, and where it lands
    reading: Option<u64>,
    read: Read,
    /// (time, done) over the last seconds, for the rate
    samples: VecDeque<(f64, u64)>,
}

/// What a transfer came to, for the app to say and act on.
pub enum Event {
    /// put whole, checked, in place (root, path), and the nodes that are to load it
    Put {
        root: String,
        path: String,
        nodes: Vec<(u64, u32)>,
    },
    /// got whole: where it went (natively a path; in the browser the name given to it to save)
    Got {
        #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
        to: String,
    },
    Failed {
        name: String,
        why: String,
    },
    /// got whole, to be played: natively where it was written, in the browser its bytes
    Play {
        /// (in its folder)
        path: String,
        #[cfg(not(target_arch = "wasm32"))]
        at: std::path::PathBuf,
        #[cfg(target_arch = "wasm32")]
        bytes: Vec<u8>,
    },
    /// one to be played did not come (it is forgotten)
    PlayFailed {
        path: String,
        why: String,
    },
}

#[derive(Default)]
pub struct Transfers {
    pub list: Vec<Transfer>,
    next: u32,
}

/// A file's name as people know it: its path's last part.
pub fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, b)| b)
}

pub fn hex_sha256(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

impl Transfer {
    pub fn is_put(&self) -> bool {
        matches!(self.way, Way::Put(_))
    }

    /// It has not failed: it will be whole, if it is let be.
    pub fn is_under_way(&self) -> bool {
        !matches!(self.state, State::Failed(_))
    }

    /// Bytes a second over the last few seconds (None until there is a rate to tell).
    pub fn rate(&self) -> Option<f64> {
        let (&(t0, d0), &(t1, d1)) = (self.samples.front()?, self.samples.back()?);
        (t1 - t0 > 0.5 && d1 > d0).then(|| (d1 - d0) as f64 / (t1 - t0))
    }

    fn moved(&mut self, now: f64, done: u64) {
        self.done = done;
        self.samples.push_back((now, done));
        while self.samples.len() > 2 && self.samples.front().is_some_and(|&(t, _)| now - t > 5.0) {
            self.samples.pop_front();
        }
    }

    /// Starts reading the piece at `offset` (off the frame); `wake` once it is read.
    fn read_at(&mut self, offset: u64, wake: impl Fn() + Send + 'static) {
        let Way::Put(src) = &self.way else { return };
        let len = PIECE.min(self.size - offset);
        self.reading = Some(offset);
        let slot = self.read.clone();
        let held = move |b: &[u8]| {
            let piece = b[offset as usize..(offset + len) as usize].to_vec();
            let sha = hex_sha256(&piece);
            Ok((piece, sha))
        };
        let src = src.clone();
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::thread::spawn(move || {
                use std::io::{Read, Seek, SeekFrom};
                let p = match src {
                    Source::Path(p) => p,
                    Source::Bytes(b) => {
                        slot.lock().unwrap().push((offset, held(&b)));
                        return wake();
                    }
                };
                let got = (|| {
                    let mut f = std::fs::File::open(&p)?;
                    f.seek(SeekFrom::Start(offset))?;
                    let mut b = vec![0; len as usize];
                    f.read_exact(&mut b)?;
                    Ok::<_, std::io::Error>(b)
                })()
                .map_err(|e| format!("cannot read {}: {e}", p.display()))
                .map(|b| {
                    let h = hex_sha256(&b);
                    (b, h)
                });
                slot.lock().unwrap().push((offset, got));
                wake();
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let h = match src {
                Source::Blob(h) => h,
                Source::Bytes(b) => {
                    slot.lock().unwrap().push((offset, held(&b)));
                    return wake();
                }
            };
            wasm_bindgen_futures::spawn_local(async move {
                let got = crate::webfile::read(h, offset, len).await.map(|b| {
                    let s = hex_sha256(&b);
                    (b, s)
                });
                slot.lock().unwrap().push((offset, got));
                wake();
            });
        }
    }

    /// Lets go of what the transfer holds open (a chosen browser file, a part being written).
    fn close(&mut self) {
        match &mut self.way {
            #[cfg(target_arch = "wasm32")]
            Way::Put(Source::Blob(h)) => crate::webfile::forget(*h),
            #[cfg(not(target_arch = "wasm32"))]
            Way::Get(Sink::Path { file, .. }) => *file = None,
            _ => {}
        }
    }

    fn fail(&mut self, why: String) -> Event {
        self.state = State::Failed(why.clone());
        self.asked = None;
        self.reading = None;
        if self.play {
            return Event::PlayFailed {
                path: self.path.clone(),
                why,
            };
        }
        Event::Failed {
            name: name_of(&self.path).to_string(),
            why,
        }
    }
}

/// The hidden part a get is written into, beside where it goes.
#[cfg(not(target_arch = "wasm32"))]
pub fn part_of(to: &std::path::Path) -> std::path::PathBuf {
    let name = to
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    to.with_file_name(format!(".{name}.part"))
}

/// `to`, or the first free "stem-N.ext" beside it.
#[cfg(not(target_arch = "wasm32"))]
pub fn free_name(to: &std::path::Path) -> std::path::PathBuf {
    if !to.exists() {
        return to.to_path_buf();
    }
    let stem = to
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = to
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (1..)
        .map(|k| to.with_file_name(format!("{stem}-{k}{ext}")))
        .find(|p| !p.exists())
        .expect("a free name")
}

impl Transfers {
    /// Puts a file on the engine as `root`/`path`.
    pub fn put(&mut self, root: &str, path: &str, size: u64, src: Source) {
        self.add(root, path, size, Way::Put(src));
    }

    /// Puts a file on the engine for a node, as `path` in the input folder or beside that.
    pub fn put_for(&mut self, node: (u64, u32), path: &str, bytes: Vec<u8>) {
        // (the node takes the file chosen last)
        for t in &mut self.list {
            t.nodes.retain(|n| *n != node);
        }
        let n = bytes.len().min(ENDS as usize);
        let ends = Some([hex_sha256(&bytes[..n]), hex_sha256(&bytes[bytes.len() - n..])]);
        let size = bytes.len() as u64;
        if let Some(t) = self.list.iter_mut().find(|t| t.ends == ends && t.size == size) {
            t.nodes.push(node);
            let id = t.id;
            return self.resume(id);
        }
        self.push("input", path, size, Way::Put(Source::Bytes(Arc::new(bytes))));
        let t = self.list.last_mut().expect("just added");
        t.ends = ends;
        t.named = false;
        t.nodes.push(node);
    }

    /// Gets `root`/`path` from the engine (its size is learnt with the first piece).
    pub fn get(&mut self, root: &str, path: &str, sink: Sink) {
        self.add(root, path, 0, Way::Get(sink));
    }

    /// Gets `root`/`path` to be played: answers whether it will come (not while the same file is being downloaded).
    pub fn play(&mut self, root: &str, path: &str, sink: Sink) -> bool {
        let same = |t: &&Transfer| t.root == root && t.path == path && t.state == State::Running;
        if let Some(t) = self.list.iter().find(same) {
            return t.play;
        }
        self.add(root, path, 0, Way::Get(sink));
        self.list.last_mut().expect("just added").play = true;
        true
    }

    /// How far the file being got to be played has come, 0 to 1.
    pub fn played_part(&self, path: &str) -> f32 {
        let t = self.list.iter().find(|t| t.play && t.path == path);
        t.map_or(0.0, |t| t.done as f32 / t.size.max(1) as f32)
    }

    /// Forgets the files got to be played that did not come.
    pub fn forget_failed_plays(&mut self) {
        self.list.retain(|t| !t.play || !matches!(t.state, State::Failed(_)));
    }

    /// Forgets the videos being got to be played, but for `path` (a sound or a text is opened outside, whatever is shown).
    pub fn forget_plays(&mut self, but: Option<&str>) {
        let video = |t: &Transfer| pixelago_protocol::file_kind(&t.path) == Some("video");
        self.list
            .retain(|t| !t.play || !video(t) || but == Some(t.path.as_str()));
    }

    fn add(&mut self, root: &str, path: &str, size: u64, way: Way) {
        // (the same file again: the new one replaces a stopped or failed one; one under way stays)
        if let Some(i) = self
            .list
            .iter()
            .position(|t| t.root == root && t.path == path && t.named)
        {
            if self.list[i].state == State::Running {
                return;
            }
            self.list.remove(i).close();
        }
        self.push(root, path, size, way);
    }

    fn push(&mut self, root: &str, path: &str, size: u64, way: Way) {
        self.next += 1;
        self.list.push(Transfer {
            id: self.next,
            root: root.into(),
            path: path.into(),
            size,
            done: 0,
            way,
            state: State::Running,
            play: false,
            ends: None,
            named: true,
            nodes: Vec::new(),
            asked: None,
            asked_at: 0.0,
            synced: false,
            reading: None,
            read: Arc::default(),
            samples: VecDeque::new(),
        });
    }

    pub fn pause(&mut self, id: u32) {
        if let Some(t) = self.list.iter_mut().find(|t| t.id == id && t.state == State::Running) {
            t.state = State::Paused;
        }
    }

    pub fn resume(&mut self, id: u32) {
        if let Some(t) = self.list.iter_mut().find(|t| t.id == id && t.state != State::Running) {
            t.state = State::Running;
            t.synced = false;
            t.asked = None;
            t.reading = None;
        }
    }

    /// Ends a transfer: a put's part on the engine is deleted (if connected), a get's part here.
    pub fn cancel(&mut self, id: u32, conn: Option<&mut Conn>) {
        let Some(i) = self.list.iter().position(|t| t.id == id) else {
            return;
        };
        let mut t = self.list.remove(i);
        t.close();
        match &t.way {
            Way::Put(_) => {
                // (nothing of one without a name yet has come)
                if let Some(c) = conn.filter(|_| t.named) {
                    c.send(&ClientMsg::CancelPut {
                        root: t.root.clone(),
                        path: t.path.clone(),
                        forget: true,
                    });
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Way::Get(Sink::Path { to, .. }) => {
                let _ = std::fs::remove_file(part_of(to));
            }
            #[cfg(target_arch = "wasm32")]
            Way::Get(_) => {}
        }
    }

    /// The connection was lost: what was under way waits for it.
    pub fn on_closed(&mut self) {
        for t in &mut self.list {
            t.asked = None;
            t.synced = false;
            if t.state == State::Running {
                t.state = State::Waiting;
            }
        }
    }

    /// Each frame while connected to an engine that takes transfers: sends what is ready to go. `wake` asks for a
    /// frame (a piece has been read).
    pub fn tick(&mut self, now: f64, conn: &mut Conn, wake: impl Fn() + Clone + Send + 'static) -> Vec<Event> {
        let mut said = Vec::new();
        for t in &mut self.list {
            if t.state == State::Waiting {
                t.state = State::Running;
            }
            // (a piece asked for that never came, its frame lost: asked again)
            if !t.is_put() && t.asked.is_some() && now - t.asked_at > ASK_AGAIN {
                t.asked = None;
            }
            if t.state != State::Running || t.asked.is_some() {
                continue;
            }
            match &t.way {
                Way::Get(_) => {
                    t.asked_at = now;
                    t.asked = Some(conn.send(&ClientMsg::GetFile {
                        root: t.root.clone(),
                        path: t.path.clone(),
                        offset: t.done,
                    }));
                }
                Way::Put(_) if !t.synced => {
                    t.asked = Some(conn.send(&ClientMsg::PutFile {
                        root: t.root.clone(),
                        path: t.path.clone(),
                        size: t.size,
                        ends: t.ends.clone().filter(|_| !t.named),
                    }));
                }
                Way::Put(_) => {
                    let got = {
                        let mut r = t.read.lock().unwrap();
                        r.retain(|(o, _)| *o >= t.done);
                        r.iter().position(|(o, _)| *o == t.done).map(|k| r.remove(k))
                    };
                    match got {
                        Some((_, Err(why))) => said.push(t.fail(why)),
                        Some((offset, Ok((bytes, sha)))) => {
                            let next = offset + bytes.len() as u64;
                            t.reading = None;
                            t.asked = Some(conn.put_chunk(&t.root, &t.path, t.size, offset, bytes, sha));
                            // (the next piece is read while the engine writes this one)
                            if next < t.size {
                                t.read_at(next, wake.clone());
                            }
                        }
                        None if t.reading != Some(t.done) => t.read_at(t.done, wake.clone()),
                        None => {}
                    }
                }
            }
        }
        said
    }

    /// The engine's `PutAt`, which answers the message `re`: where a put stands; answers what it came to, if it ended.
    pub fn on_put_at(
        &mut self,
        now: f64,
        re: Option<u64>,
        root: &str,
        path: &str,
        offset: u64,
        done: bool,
    ) -> Option<Event> {
        let puts = |t: &Transfer| t.is_put() && t.root == root && t.state != State::Waiting;
        let asked = self.list.iter().position(|t| puts(t) && re.is_some() && t.asked == re);
        let i = asked.or_else(|| self.list.iter().position(|t| puts(t) && t.named && t.path == path))?;
        let t = &mut self.list[i];
        t.path = path.to_string();
        t.named = true;
        t.asked = None;
        t.synced = true;
        t.moved(now, offset);
        if !done {
            return None;
        }
        let mut t = self.list.remove(i);
        t.close();
        Some(Event::Put {
            root: t.root,
            path: t.path,
            nodes: t.nodes,
        })
    }

    /// A piece got; answers what the get came to, if it ended.
    pub fn on_file_data(
        &mut self,
        now: f64,
        root: &str,
        path: &str,
        size: u64,
        offset: u64,
        bytes: Vec<u8>,
    ) -> Option<Event> {
        let i = self
            .list
            .iter()
            .position(|t| !t.is_put() && t.root == root && t.path == path && t.asked.is_some())?;
        let t = &mut self.list[i];
        t.asked = None;
        if offset != t.done {
            // (not the piece asked for: ask again from where it stands)
            return None;
        }
        t.size = size;
        if let Err(why) = write_piece(t, &bytes) {
            return Some(t.fail(why));
        }
        let done = t.done + bytes.len() as u64;
        t.moved(now, done);
        if done < size {
            if bytes.is_empty() {
                return Some(t.fail("the engine sent nothing".into()));
            }
            return None;
        }
        let mut t = self.list.remove(i);
        t.close();
        #[cfg(target_arch = "wasm32")]
        if t.play
            && let Way::Get(Sink::Memory(bytes)) = t.way
        {
            return Some(Event::Play { path: t.path, bytes });
        }
        match finish_get(&mut t) {
            #[cfg(not(target_arch = "wasm32"))]
            Ok(to) if t.play => Some(Event::Play {
                path: t.path,
                at: to.into(),
            }),
            Ok(to) => Some(Event::Got { to }),
            Err(why) => {
                self.list.insert(i, t);
                Some(self.list[i].fail(why))
            }
        }
    }

    /// An error the engine answered a transfer's message with: that transfer fails with it (answers whether it was
    /// one's).
    pub fn on_error(&mut self, re: Option<u64>, message: &str) -> Option<Event> {
        let re = re?;
        let t = self.list.iter_mut().find(|t| t.asked == Some(re))?;
        Some(t.fail(message.to_string()))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn write_piece(t: &mut Transfer, bytes: &[u8]) -> Result<(), String> {
    use std::io::{Seek, SeekFrom, Write};
    let Way::Get(Sink::Path { to, file, .. }) = &mut t.way else {
        return Ok(());
    };
    let part = part_of(to);
    if file.is_none() {
        if let Some(dir) = part.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(t.done == 0)
            .open(&part)
            .map_err(|e| format!("{}: {e}", part.display()))?;
        *file = Some(f);
    }
    let f = file.as_mut().expect("opened");
    f.seek(SeekFrom::Start(t.done))
        .and_then(|_| f.write_all(bytes))
        .map_err(|e| format!("{}: {e}", part.display()))
}

#[cfg(target_arch = "wasm32")]
fn write_piece(t: &mut Transfer, bytes: &[u8]) -> Result<(), String> {
    if let Way::Get(Sink::Memory(m)) = &mut t.way {
        m.truncate(t.done as usize);
        m.extend_from_slice(bytes);
    }
    Ok(())
}

/// A get whole: natively its part renamed into place; in the browser given to it to save. Answers where it went.
#[cfg(not(target_arch = "wasm32"))]
fn finish_get(t: &mut Transfer) -> Result<String, String> {
    let Way::Get(Sink::Path { to, free, .. }) = &t.way else {
        return Err("not a get".into());
    };
    let part = part_of(to);
    if t.size == 0 {
        std::fs::write(&part, b"").map_err(|e| format!("{}: {e}", part.display()))?;
    }
    let at = if *free { free_name(to) } else { to.clone() };
    std::fs::rename(&part, &at).map_err(|e| format!("{}: {e}", at.display()))?;
    Ok(at.display().to_string())
}

#[cfg(target_arch = "wasm32")]
fn finish_get(t: &mut Transfer) -> Result<String, String> {
    let Way::Get(Sink::Memory(m)) = &mut t.way else {
        return Err("not a get".into());
    };
    let bytes = std::mem::take(m);
    let name = name_of(&t.path).to_string();
    SAVE.with(|s| s.borrow_mut().push((name.clone(), bytes)));
    Ok(name)
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// Files got whole, for the app to give the browser to save (it holds the egui context): `take_saves`.
    static SAVE: std::cell::RefCell<Vec<(String, Vec<u8>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Files got whole in the browser, to save.
#[cfg(target_arch = "wasm32")]
pub fn take_saves() -> Vec<(String, Vec<u8>)> {
    SAVE.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn a_get_is_written_into_its_part_then_put_in_place() {
        let dir = std::env::temp_dir().join(format!("pixelago-transfers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let to = dir.join("a.png");
        std::fs::write(&to, b"there already").unwrap();
        let mut ts = Transfers::default();
        ts.get(
            "output",
            "x/a.png",
            Sink::Path {
                to: to.clone(),
                free: true,
                file: None,
            },
        );
        ts.list[0].asked = Some(1);
        assert!(
            ts.on_file_data(0.0, "output", "x/a.png", 6, 0, b"abc".to_vec())
                .is_none()
        );
        assert!(part_of(&to).exists());
        // (a piece not asked for is not written)
        assert!(
            ts.on_file_data(0.1, "output", "x/a.png", 6, 3, b"def".to_vec())
                .is_none()
        );
        assert_eq!(ts.list[0].done, 3);
        ts.list[0].asked = Some(2);
        match ts.on_file_data(1.0, "output", "x/a.png", 6, 3, b"def".to_vec()) {
            Some(Event::Got { to: at, .. }) => {
                assert_eq!(std::fs::read(&at).unwrap(), b"abcdef");
                assert!(at.ends_with("a-1.png"), "{at}");
            }
            _ => panic!("got whole"),
        }
        assert!(!part_of(&to).exists() && ts.list.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_for_a_node_takes_the_name_the_engine_gives_it() {
        let mut ts = Transfers::default();
        let song = |b: u8| vec![b; 3 << 20];
        ts.put_for((1, 5), "a.wav", song(1));
        ts.put_for((1, 6), "a.wav", song(2)); // another file of that name
        ts.put_for((1, 7), "a.wav", song(1)); // the first again
        assert_eq!((ts.list.len(), ts.list[0].nodes.len()), (2, 2));
        (ts.list[0].asked, ts.list[1].asked) = (Some(1), Some(2));
        assert!(
            ts.on_put_at(0.0, Some(2), "input", "a copy.wav", 0, false).is_none()
                && ts.on_put_at(0.0, Some(1), "input", "a.wav", 0, false).is_none()
        );
        assert_eq!((&*ts.list[0].path, &*ts.list[1].path), ("a.wav", "a copy.wav"));
        // (one that is there already is done at once; the node takes what was chosen last)
        ts.put_for((1, 5), "b.wav", song(3));
        ts.list[2].asked = Some(3);
        match ts.on_put_at(0.0, Some(3), "input", "b.wav", 3 << 20, true) {
            Some(Event::Put { path, nodes, .. }) => assert_eq!((&*path, nodes), ("b.wav", vec![(1, 5)])),
            _ => panic!("done"),
        }
        assert_eq!(ts.list[0].nodes, [(1, 7)]);
    }

    #[test]
    fn a_lost_connection_waits_and_an_error_fails_its_transfer() {
        let mut ts = Transfers::default();
        ts.put("models", "vae/a.safetensors", 10, Source::Path("/nonexistent".into()));
        ts.list[0].asked = Some(7);
        assert!(ts.on_error(Some(6), "other").is_none());
        assert!(matches!(ts.on_error(Some(7), "no room"), Some(Event::Failed { .. })));
        assert_eq!(ts.list[0].state, State::Failed("no room".into()));
        ts.resume(ts.list[0].id);
        ts.on_closed();
        assert_eq!(ts.list[0].state, State::Waiting);
        // (the same file again replaces one that is not under way)
        ts.put("models", "vae/a.safetensors", 12, Source::Path("/nonexistent".into()));
        assert_eq!((ts.list.len(), ts.list[0].size), (1, 12));
    }
}
