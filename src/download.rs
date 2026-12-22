//! The one downloader every download of the app goes through (native): model files, NVIDIA's CUDA libraries and
//! updates. A download goes into a file of the caller's choosing (its `part`), hashed as it arrives; one cut short (the
//! network gone, stopped, the app closed) leaves what came, and the next download into the same `part` reads that
//! back and asks the server for the rest only (an HTTP Range request; a server that ignores it sends the whole file
//! again, which then starts over). It can be stopped between reads, reports its progress, and checks the size and
//! SHA-256 where they are known: a file that does not check is removed, so the next try starts afresh. The caller
//! puts the finished `part` where it belongs.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use sha2::{Digest, Sha256};

/// What to download: its address, and its size and SHA-256 (lowercase hex) where known.
#[derive(Clone, Copy, Debug)]
pub struct Want<'a> {
    pub url: &'a str,
    pub size: Option<u64>,
    pub sha256: Option<&'a str>,
}

/// What a download is doing, for its progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// reading back what an earlier download left in `part`, to carry on from it
    Resuming,
    /// receiving
    Fetching,
}

/// Why a download did not finish.
#[derive(Debug)]
pub enum Error {
    /// the request failed (no connection, the server refused it, an HTTP error status)
    Request(String),
    /// the connection broke while the file came (what came is kept, to carry on from)
    CutShort(String),
    /// `part` could not be read or written (what came is kept)
    File(std::io::Error),
    /// more bytes came than the file's known size (`part` removed)
    TooLarge,
    /// the whole file came, and its size or SHA-256 is not the one wanted (`part` removed)
    Mismatch,
    /// asked to stop (what came is kept)
    Stopped,
}

impl Error {
    /// The disk holding `part` is full (ENOSPC, ERROR_DISK_FULL).
    pub fn disk_full(&self) -> bool {
        matches!(self, Error::File(e) if matches!(e.raw_os_error(), Some(28) | Some(112)))
    }
}

/// Downloads `want` into `part`, carrying on from what `part` holds (when the size is known), until it is whole and
/// checks, `stop` is set, or it fails. `progress(phase, done)` is told the bytes of the file in `part` as they grow
/// (for a resumed download first while what was there is read back, then from that on), and `fetched(n)` each `n`
/// bytes that come over the network (for a rate).
pub fn download(
    want: Want,
    part: &Path,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(Phase, u64),
    fetched: &mut dyn FnMut(u64),
) -> Result<(), Error> {
    let mut hash = Sha256::new();
    // what an earlier download left (only when the size is known: whether it is whole needs it)
    let mut have = match want.size {
        Some(size) => match std::fs::metadata(part) {
            Ok(m) if m.len() <= size => m.len(),
            Ok(_) => {
                let _ = std::fs::remove_file(part);
                0
            }
            Err(_) => 0,
        },
        None => 0,
    };
    let mut buf = vec![0u8; 1 << 20];
    if have > 0 {
        progress(Phase::Resuming, 0);
        let mut f = std::fs::File::open(part).map_err(Error::File)?;
        let mut read = 0u64;
        while read < have {
            if stop.load(Ordering::Relaxed) {
                return Err(Error::Stopped);
            }
            let n = f.read(&mut buf).map_err(Error::File)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            read += n as u64;
            progress(Phase::Resuming, read);
        }
        have = read;
    }
    progress(Phase::Fetching, have);
    if want.size != Some(have) {
        let mut req = ureq::get(want.url);
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let resp = req.call().map_err(|e| Error::Request(e.to_string()))?;
        // (a server that ignores the range sends it all again)
        let mut out = if have > 0 && resp.status().as_u16() == 206 {
            std::fs::OpenOptions::new().append(true).open(part)
        } else {
            hash = Sha256::new();
            have = 0;
            progress(Phase::Fetching, 0);
            std::fs::File::create(part)
        }
        .map_err(Error::File)?;
        let mut body = resp.into_body().into_reader();
        loop {
            if stop.load(Ordering::Relaxed) {
                let _ = out.sync_all();
                return Err(Error::Stopped);
            }
            let n = body.read(&mut buf).map_err(|e| Error::CutShort(e.to_string()))?;
            if n == 0 {
                break;
            }
            have += n as u64;
            if want.size.is_some_and(|s| have > s) {
                drop(out);
                let _ = std::fs::remove_file(part);
                return Err(Error::TooLarge);
            }
            hash.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(Error::File)?;
            fetched(n as u64);
            progress(Phase::Fetching, have);
        }
        out.sync_all().map_err(Error::File)?;
    }
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if want.size.is_some_and(|s| s != have) || want.sha256.is_some_and(|s| !s.eq_ignore_ascii_case(&hex)) {
        let _ = std::fs::remove_file(part);
        return Err(Error::Mismatch);
    }
    Ok(())
}

/// Bytes a second over the last few seconds.
pub struct Rate {
    since: Instant,
    bytes: u64,
    rate: f64,
}

impl Rate {
    pub fn new() -> Rate {
        Rate {
            since: Instant::now(),
            bytes: 0,
            rate: 0.0,
        }
    }

    /// `n` more bytes came: the rate now.
    pub fn add(&mut self, n: u64) -> f64 {
        self.bytes += n;
        let t = self.since.elapsed().as_secs_f64();
        if t >= 1.0 {
            let now = self.bytes as f64 / t;
            self.rate = if self.rate == 0.0 {
                now
            } else {
                0.6 * self.rate + 0.4 * now
            };
            self.since = Instant::now();
            self.bytes = 0;
        }
        self.rate
    }
}

/// A server on this machine for the downloads' tests: serves `body` (honouring a Range header when `ranges`) for `n`
/// requests, cutting the first response off after `cut` bytes when given. Answers the address of a file on it.
#[cfg(test)]
pub fn serve(body: Vec<u8>, n: usize, ranges: bool, cut: Option<usize>) -> String {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for (i, s) in server.incoming().take(n).enumerate() {
            let mut s = s.unwrap();
            let mut req = [0u8; 4096];
            let got = s.read(&mut req).unwrap_or(0);
            let text = String::from_utf8_lossy(&req[..got]).to_lowercase();
            let from = text
                .lines()
                .find_map(|l| l.strip_prefix("range: bytes="))
                .and_then(|r| r.split('-').next()?.trim().parse::<usize>().ok())
                .filter(|_| ranges);
            let (head, rest) = match from {
                Some(f) => (
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {f}-{}/{}\r\nConnection: close\r\n\r\n",
                        body.len() - f,
                        body.len() - 1,
                        body.len()
                    ),
                    &body[f..],
                ),
                None => (
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    ),
                    &body[..],
                ),
            };
            let _ = s.write_all(head.as_bytes());
            match cut.filter(|_| i == 0) {
                Some(c) => {
                    let _ = s.write_all(&rest[..c.min(rest.len())]);
                    let _ = s.flush();
                    // (closed early: the client reads fewer bytes than Content-Length said)
                }
                None => {
                    let _ = s.write_all(rest);
                }
            }
        }
    });
    format!("http://127.0.0.1:{port}/file.bin")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
    }

    fn run(want: Want, part: &Path, stop: &AtomicBool) -> (Result<(), Error>, Vec<(Phase, u64)>, u64) {
        let (mut seen, mut net) = (vec![], 0u64);
        let r = download(want, part, stop, &mut |ph, d| seen.push((ph, d)), &mut |n| net += n);
        (r, seen, net)
    }

    #[test]
    fn cut_short_then_resumed_from_where_it_stopped() {
        let body: Vec<u8> = (0..3_000_000u32).map(|i| (i * 13 % 251) as u8).collect();
        let dir = std::env::temp_dir().join(format!("pixelago-download-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join("a.part");
        let sha = hex(&body);
        let no = AtomicBool::new(false);
        // the first answer breaks off after 1.2 MB: an error, and what came is kept
        let url = serve(body.clone(), 2, true, Some(1_200_000));
        let want = Want {
            url: &url,
            size: Some(body.len() as u64),
            sha256: Some(&sha),
        };
        let (r, _, _) = run(want, &part, &no);
        assert!(matches!(r, Err(Error::CutShort(_))), "{r:?}");
        let kept = std::fs::metadata(&part).unwrap().len();
        assert!(kept > 0 && kept < body.len() as u64, "{kept}");
        // the second asks for the rest only
        let (r, seen, net) = run(want, &part, &no);
        r.unwrap();
        assert_eq!(net, body.len() as u64 - kept, "only the rest came over the network");
        assert!(seen.contains(&(Phase::Resuming, kept)));
        assert_eq!(seen.last(), Some(&(Phase::Fetching, body.len() as u64)));
        assert_eq!(std::fs::read(&part).unwrap(), body);
        // a whole part is checked without asking anyone (no server: the address does not answer)
        let gone = Want {
            url: "http://127.0.0.1:9/x",
            ..want
        };
        run(gone, &part, &no).0.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_server_without_ranges_starts_over_and_stop_keeps_what_came() {
        let body: Vec<u8> = (0..500_000u32).map(|i| (i * 7 % 241) as u8).collect();
        let dir = std::env::temp_dir().join(format!("pixelago-download-b-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join("b.part");
        let sha = hex(&body);
        let no = AtomicBool::new(false);
        // a part of the right length but other bytes, from a server that ignores Range: replaced whole
        std::fs::write(&part, vec![9u8; 200_000]).unwrap();
        let url = serve(body.clone(), 1, false, None);
        let want = Want {
            url: &url,
            size: Some(body.len() as u64),
            sha256: Some(&sha),
        };
        let (r, _, net) = run(want, &part, &no);
        r.unwrap();
        assert_eq!(net, body.len() as u64);
        assert_eq!(std::fs::read(&part).unwrap(), body);
        // stopped: an error, and the part stays
        let yes = AtomicBool::new(true);
        std::fs::write(&part, &body[..1000]).unwrap();
        assert!(matches!(run(want, &part, &yes).0, Err(Error::Stopped)));
        assert_eq!(std::fs::metadata(&part).unwrap().len(), 1000);
        // a wrong checksum, or more bytes than the size: refused, and the part removed
        std::fs::remove_file(&part).unwrap();
        let url = serve(body.clone(), 2, true, None);
        let bad = Want {
            url: &url,
            size: Some(body.len() as u64),
            sha256: Some(&"0".repeat(64)),
        };
        assert!(matches!(run(bad, &part, &no).0, Err(Error::Mismatch)));
        assert!(!part.exists());
        let small = Want {
            url: &url,
            size: Some(1000),
            sha256: None,
        };
        assert!(matches!(run(small, &part, &no).0, Err(Error::TooLarge)));
        assert!(!part.exists());
        // nothing known about the file: it comes whole, unchecked
        let url = serve(body.clone(), 1, true, None);
        let any = Want {
            url: &url,
            size: None,
            sha256: None,
        };
        run(any, &part, &no).0.unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body);
        let _ = std::fs::remove_dir_all(dir);
    }
}
