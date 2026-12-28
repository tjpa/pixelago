//! The connection to an engine: a WebSocket (ewebsock, native and web) speaking pixelago-protocol. Each message sent
//! is numbered, and what the engine answers it with carries that number (`Incoming::Msg`'s second part). Messages arrive
//! as `Incoming`: an `Image` message and the PNG frame after it become one `Incoming::Image`, a `Preview` and its RGB
//! frame one `Incoming::Preview`, an `ImageData` and its PNG one `Incoming::ImageData`, a `FileData` and its piece
//! one `Incoming::FileData`.
//!
//! Binary frames are paired with the messages announcing them in order, through a queue, not with just the last one,
//! and each is checked against the length its message announced: one that does not match is dropped, and what waits
//! with it, rather than given to the wrong message. (In the browser the socket would hand frames over out of order
//! once this app had sent one, read from `Blob`s; `webfile::keep_frames_in_order` keeps them ArrayBuffers.)

use ewebsock::{Options, WsEvent, WsMessage, WsReceiver, WsSender};
use pixelago_protocol::{ClientMsg, Reply, ServerMsg};

pub enum Incoming {
    Opened,
    /// A message, and the number of the message of this connection's it answers (`Conn::send`), if it answers one.
    Msg(ServerMsg, Option<u64>),
    /// An image message with its PNG.
    Image {
        node: u32,
        path: String,
        /// the input it came in by, for one the node shows and did not save (Compare images)
        input: Option<String>,
        png: Vec<u8>,
    },
    /// A saved video: its name in the output folder, its sides, its length in seconds, and its first frame (a JPEG).
    Video {
        node: u32,
        name: String,
        size: [u32; 2],
        secs: f32,
        jpeg: Vec<u8>,
    },
    /// A sampler's preview: w x h RGB.
    Preview {
        node: u32,
        w: u32,
        h: u32,
        rgb: Vec<u8>,
    },
    /// An image asked for by name, with its PNG.
    ImageData {
        folder: String,
        name: String,
        max: u32,
        /// its own size, however small it was sent
        full: Option<[u32; 2]>,
        png: Vec<u8>,
    },
    /// A piece of a file asked for with `GetFile` (protocol 17): `bytes` from `offset` of the file's `size`.
    FileData {
        root: String,
        path: String,
        size: u64,
        offset: u64,
        bytes: Vec<u8>,
    },
    /// A hello this app cannot read, with the protocol it announced and what to say.
    UnreadableHello {
        protocol: u32,
        error: String,
    },
    Error(String),
    Closed,
}

/// A message whose binary frame is still to come: what it says, and the frame's length.
enum Pending {
    Video {
        node: u32,
        name: String,
        size: [u32; 2],
        secs: f32,
        bytes: u64,
    },
    Image {
        node: u32,
        path: String,
        input: Option<String>,
        bytes: u64,
    },
    Preview {
        node: u32,
        w: u32,
        h: u32,
    },
    ImageData {
        folder: String,
        name: String,
        max: u32,
        bytes: u64,
        full: Option<[u32; 2]>,
    },
    FileData {
        root: String,
        path: String,
        size: u64,
        offset: u64,
        bytes: u64,
    },
}

impl Pending {
    /// What a message whose frame is still to come says (None for one without a frame).
    fn of(m: &ServerMsg) -> Option<Pending> {
        Some(match m {
            ServerMsg::Image {
                node,
                path,
                bytes,
                input,
                ..
            } => Pending::Image {
                node: *node,
                path: path.clone(),
                input: input.clone(),
                bytes: *bytes,
            },
            ServerMsg::Video {
                node,
                name,
                bytes,
                w,
                h,
                frames,
                fps,
                ..
            } => Pending::Video {
                node: *node,
                name: name.clone(),
                size: [*w, *h],
                secs: (*frames as f64 / fps.max(1e-3)) as f32,
                bytes: *bytes,
            },
            ServerMsg::Preview { node, w, h, .. } => Pending::Preview {
                node: *node,
                w: *w,
                h: *h,
            },
            ServerMsg::ImageData {
                folder,
                name,
                max,
                bytes,
                full,
                ..
            } => Pending::ImageData {
                full: *full,
                folder: folder.clone(),
                name: name.clone(),
                max: *max,
                bytes: *bytes,
            },
            ServerMsg::FileData {
                root,
                path,
                size,
                offset,
                bytes,
            } => Pending::FileData {
                root: root.clone(),
                path: path.clone(),
                size: *size,
                offset: *offset,
                bytes: *bytes,
            },
            _ => return None,
        })
    }

    /// The message with its frame, if the frame is the one announced (its length).
    fn with(self, b: Vec<u8>) -> Option<Incoming> {
        let len = b.len() as u64;
        match self {
            Pending::Image {
                node,
                path,
                input,
                bytes,
            } if bytes == len => Some(Incoming::Image {
                node,
                path,
                input,
                png: b,
            }),
            Pending::Video {
                node,
                name,
                size,
                secs,
                bytes,
            } if bytes == len => Some(Incoming::Video {
                node,
                name,
                size,
                secs,
                jpeg: b,
            }),
            Pending::ImageData {
                folder,
                name,
                max,
                bytes,
                full,
            } if bytes == len => Some(Incoming::ImageData {
                full,
                folder,
                name,
                max,
                png: b,
            }),
            Pending::FileData {
                root,
                path,
                size,
                offset,
                bytes,
            } if bytes == len => Some(Incoming::FileData {
                root,
                path,
                size,
                offset,
                bytes: b,
            }),
            Pending::Preview { node, w, h } if preview_fits(w, h, b.len()) => {
                Some(Incoming::Preview { node, w, h, rgb: b })
            }
            _ => None,
        }
    }
}

pub struct Conn {
    tx: WsSender,
    rx: WsReceiver,
    /// The messages whose binary frames are still to come, in order.
    pending: std::collections::VecDeque<Pending>,
    /// The protocol the engine's hello announced, for naming a mismatch when a message cannot be read.
    protocol: Option<u32>,
    /// Whether it has opened.
    opened: bool,
    /// Whether anything has arrived since this was last asked (`heard`).
    heard: bool,
    /// The number of the last message sent.
    sent: u64,
    /// (protocol 19) while an engine on another machine has not taken the access token, what the app sends (but the
    /// token itself) waits here, sent once it has (`release`)
    held: Option<Vec<WsMessage>>,
}

/// An engine's address as shown: without its scheme, but for TLS's (`wss://`), and the last slash.
pub fn shown(url: &str) -> &str {
    url.trim_start_matches("ws://").trim_end_matches('/')
}

/// An engine's address without its scheme or the last slash: `host:port`.
#[cfg(not(target_arch = "wasm32"))]
pub fn authority(url: &str) -> &str {
    shown(url).trim_start_matches("wss://")
}

/// The most messages kept waiting for the token (an app left waiting long sends no more than these).
const HELD_MAX: usize = 1000;

/// A message as sent: numbered (pixelago_protocol::Request, without taking the message).
#[derive(serde::Serialize)]
struct Numbered<'a> {
    id: u64,
    #[serde(flatten)]
    msg: &'a ClientMsg,
}

impl Conn {
    /// Starts connecting to `url` (ws://host:port, or wss:// for TLS); `wake` asks for a repaint when something arrives.
    pub fn open(url: &str, wake: impl Fn() + Send + Sync + 'static) -> Result<Conn, String> {
        let options = Options {
            max_incoming_frame_size: 256 << 20,
            ..Default::default()
        };
        // (in the browser, frames stay in order once this app has sent one)
        #[cfg(target_arch = "wasm32")]
        crate::webfile::keep_frames_in_order();
        let (tx, rx) = ewebsock::connect_with_wakeup(url, options, wake)?;
        Ok(Conn {
            tx,
            rx,
            pending: Default::default(),
            protocol: None,
            opened: false,
            heard: false,
            sent: 0,
            held: None,
        })
    }

    /// Sends a message; answers its number, which the engine's answer to it (or its refusal) will carry.
    pub fn send(&mut self, m: &ClientMsg) -> u64 {
        self.sent += 1;
        let text = WsMessage::Text(numbered(self.sent, m));
        if matches!(m, ClientMsg::Access { .. }) {
            self.tx.send(text);
        } else {
            self.out(text);
        }
        self.sent
    }

    /// Sends a frame, or keeps it while held.
    fn out(&mut self, m: WsMessage) {
        match &mut self.held {
            Some(q) if q.len() < HELD_MAX => q.push(m),
            Some(_) => {}
            None => self.tx.send(m),
        }
    }

    /// Keeps what is sent (but the access token) until `release`: the engine on another machine answers nothing
    /// else until it has taken the token.
    pub fn hold(&mut self) {
        self.held.get_or_insert_with(Vec::new);
    }

    /// Sends what was kept, in order, and sends at once from now on.
    pub fn release(&mut self) {
        for m in self.held.take().unwrap_or_default() {
            self.tx.send(m);
        }
    }

    /// Uploads an image: the message, then its bytes. Answers the message's number. With `to` (protocol 16), a file
    /// kept under its own name in that folder of the input folder.
    pub fn upload(&mut self, name: &str, bytes: Vec<u8>, to: Option<String>) -> u64 {
        let id = self.send(&ClientMsg::Upload {
            name: name.to_string(),
            bytes: bytes.len() as u64,
            to,
        });
        self.out(WsMessage::Binary(bytes));
        id
    }

    /// Puts a piece of a file on the engine (protocol 17): the message, then its bytes. Answers the message's number.
    pub fn put_chunk(&mut self, root: &str, path: &str, size: u64, offset: u64, bytes: Vec<u8>, sha256: String) -> u64 {
        let id = self.send(&ClientMsg::PutChunk {
            root: root.to_string(),
            path: path.to_string(),
            size,
            offset,
            bytes: bytes.len() as u64,
            sha256,
        });
        self.out(WsMessage::Binary(bytes));
        id
    }

    /// Whether anything has arrived since the last call.
    pub fn heard(&mut self) -> bool {
        std::mem::take(&mut self.heard)
    }

    /// What has arrived since the last call.
    pub fn poll(&mut self) -> Vec<Incoming> {
        let mut out = Vec::new();
        while let Some(ev) = self.rx.try_recv() {
            self.heard = true;
            match ev {
                WsEvent::Opened => {
                    self.opened = true;
                    out.push(Incoming::Opened)
                }
                WsEvent::Message(WsMessage::Text(t)) => {
                    match serde_json::from_str::<Reply>(&t).map(|r| (r.msg, r.re)) {
                        Ok((m, re)) => match Pending::of(&m) {
                            Some(p) => self.pending.push_back(p),
                            None => {
                                if let ServerMsg::Hello { protocol, .. } = &m {
                                    self.protocol = Some(*protocol);
                                }
                                out.push(Incoming::Msg(m, re))
                            }
                        },
                        Err(e) => match crate::version::hello_protocol(&t) {
                            // a hello this app cannot read: what it announced decides (a protocol out of range says so)
                            Some(p) => {
                                self.protocol = Some(p);
                                out.push(Incoming::UnreadableHello {
                                    protocol: p,
                                    error: crate::version::unreadable(Some(p), &e.to_string()),
                                })
                            }
                            None => out.push(Incoming::Error(crate::version::unreadable(
                                self.protocol,
                                &e.to_string(),
                            ))),
                        },
                    }
                }
                WsEvent::Message(WsMessage::Binary(bytes)) => {
                    if let Some(p) = self.pending.pop_front() {
                        match p.with(bytes) {
                            Some(inc) => out.push(inc),
                            // (not the frame announced: the order is lost, so nothing waiting is trusted)
                            None => self.pending.clear(),
                        }
                    }
                }
                WsEvent::Message(_) => {}
                // (natively the socket's thread ends at an error, and says no more: an open connection's error is its
                // end, as when the engine was killed)
                #[cfg(not(target_arch = "wasm32"))]
                WsEvent::Error(_) if self.opened => out.push(Incoming::Closed),
                WsEvent::Error(e) => out.push(Incoming::Error(e)),
                WsEvent::Closed => out.push(Incoming::Closed),
            }
        }
        out
    }
}

fn numbered(id: u64, msg: &ClientMsg) -> String {
    serde_json::to_string(&Numbered { id, msg }).expect("a client message serializes")
}

/// Whether `len` bytes are a `w` x `h` RGB preview the app can show: both sides at least 1 and within a texture's
/// (`MAX_PREVIEW_SIDE`), and exactly three bytes a pixel, counted without overflow whatever the engine sent.
fn preview_fits(w: u32, h: u32, len: usize) -> bool {
    let side = |x: u32| (1..=MAX_PREVIEW_SIDE).contains(&x);
    side(w) && side(h) && w as usize * h as usize * 3 == len
}

/// The longest side of a preview taken (the most a texture has on every GPU the app runs on).
const MAX_PREVIEW_SIDE: u32 = 8192;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::version::{NEWEST, OLDEST, on_hello};
    use std::time::{Duration, Instant};

    /// A fake engine on a free port that sends `texts` to the first connection, then holds it open a while.
    fn fake_engine(texts: Vec<String>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            for t in texts {
                ws.send(tungstenite::Message::text(t)).unwrap();
            }
            std::thread::sleep(Duration::from_secs(3));
        });
        url
    }

    /// What arrives from `url` until `n` messages (not counting `Opened`) or 10 s.
    fn receive(url: &str, n: usize) -> Vec<Incoming> {
        let mut c = Conn::open(url, || {}).unwrap();
        let mut got = Vec::new();
        let until = Instant::now() + Duration::from_secs(10);
        while got.len() < n && Instant::now() < until {
            got.extend(c.poll().into_iter().filter(|i| !matches!(i, Incoming::Opened)));
            std::thread::sleep(Duration::from_millis(10));
        }
        got
    }

    fn hello(protocol: u32) -> String {
        format!(r#"{{"type":"hello","protocol":{protocol},"engine":"fake","catalog":[]}}"#)
    }

    /// An engine killed or cut off says no goodbye: the connection still ends.
    #[test]
    fn a_connection_cut_without_a_goodbye_is_closed() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let ws = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            drop(ws);
        });
        assert!(matches!(&receive(&url, 1)[..], [Incoming::Closed]));
    }

    #[test]
    fn an_old_engines_hello_arrives_and_is_refused() {
        let old = OLDEST - 1;
        let got = receive(&fake_engine(vec![hello(old)]), 1);
        let [Incoming::Msg(ServerMsg::Hello { protocol, .. }, None)] = &got[..] else {
            panic!("expected a hello")
        };
        assert_eq!(*protocol, old);
        let v = on_hello(*protocol);
        assert!(!v.connect && v.message.unwrap().contains("Update the engine"));
    }

    #[test]
    fn a_newer_engine_is_used_its_new_messages_pass_quietly_and_a_misread_one_names_the_mismatch() {
        let new = NEWEST + 1;
        let url = fake_engine(vec![
            hello(new),
            r#"{"type":"teleport","to":"mars"}"#.into(),
            r#"{"type":"queued","job":"one","ahead":0}"#.into(),
            r#"{"re":4,"type":"queued","job":1,"ahead":0}"#.into(),
        ]);
        let got = receive(&url, 4);
        assert!(matches!(&got[0], Incoming::Msg(ServerMsg::Hello { protocol, .. }, None) if *protocol == new));
        assert!(on_hello(new).connect);
        // a message type this app does not know: read as unknown, which the app ignores
        assert!(matches!(&got[1], Incoming::Msg(ServerMsg::Unknown, None)));
        // a known one it cannot read: the mismatch is named
        let Incoming::Error(e) = &got[2] else {
            panic!("expected an error")
        };
        assert!(
            e.contains(&format!("protocol {new}")) && e.contains("update the app"),
            "{e}"
        );
        // and what it shares with this app still reads
        assert!(matches!(
            &got[3],
            Incoming::Msg(ServerMsg::Queued { job: 1, ahead: 0 }, Some(4))
        ));
    }

    #[test]
    fn a_hello_that_cannot_be_read_still_says_its_protocol() {
        // an engine from before the catalog this app reads (its types lack "outputs")
        let url = fake_engine(vec![
            r#"{"type":"hello","protocol":1,"engine":"fake","catalog":[{"type":"X"}]}"#.into(),
        ]);
        let got = receive(&url, 1);
        let [Incoming::UnreadableHello { protocol, error }] = &got[..] else {
            panic!("expected an unreadable hello")
        };
        assert_eq!(*protocol, 1);
        assert!(
            error.contains("protocol 1") && error.contains("update the engine"),
            "{error}"
        );
        assert!(!on_hello(*protocol).connect);
    }

    #[test]
    fn at_the_same_protocol_an_unreadable_message_says_only_that() {
        let url = fake_engine(vec![hello(NEWEST), r#"{"type":"queued","job":"one"}"#.into()]);
        let got = receive(&url, 2);
        let Incoming::Error(e) = &got[1] else {
            panic!("expected an error")
        };
        assert!(
            e.starts_with("Unreadable message from the engine:") && !e.contains("protocol"),
            "{e}"
        );
    }

    /// What is sent is the protocol's `Request`: the message, numbered.
    #[test]
    fn a_message_is_sent_numbered() {
        let m = ClientMsg::SaveGraph {
            name: "g".into(),
            graph: serde_json::json!({"nodes": []}),
        };
        let r: pixelago_protocol::Request = serde_json::from_str(&super::numbered(7, &m)).unwrap();
        assert_eq!((r.id, r.msg), (Some(7), m));
        let r: pixelago_protocol::Request = serde_json::from_str(&super::numbered(8, &ClientMsg::WatchQueue)).unwrap();
        assert_eq!((r.id, r.msg), (Some(8), ClientMsg::WatchQueue));
    }

    /// A preview's size is checked without overflow: sizes whose product wraps to the bytes that came (65536 x 65536
    /// with none) are not taken, nor a side of 0 or past a texture's.
    #[test]
    fn a_frame_goes_only_to_the_message_that_announced_it() {
        let piece = |path: &str, bytes| {
            let m = ServerMsg::FileData {
                root: "output".into(),
                path: path.into(),
                size: 9,
                offset: 0,
                bytes,
            };
            Pending::of(&m).expect("a frame is announced")
        };
        assert!(piece("a.png", 3).with(vec![0; 4]).is_none(), "another message's frame");
        assert!(matches!(piece("a.png", 3).with(vec![0; 3]), Some(Incoming::FileData { path, .. }) if path == "a.png"));
        let video = || {
            Pending::of(&ServerMsg::Video {
                job: 1,
                node: 7,
                path: "out/a.mp4".into(),
                name: "a.mp4".into(),
                bytes: 3,
                size: 1 << 33,
                w: 1344,
                h: 768,
                frames: 124,
                fps: 24.0,
                sound: true,
            })
            .expect("a frame is announced")
        };
        assert!(video().with(vec![0; 4]).is_none());
        assert!(matches!(
            video().with(vec![0; 3]),
            Some(Incoming::Video {
                node: 7,
                size: [1344, 768],
                ..
            })
        ));
        assert!(
            Pending::of(&ServerMsg::Error {
                message: "x".into(),
                code: None
            })
            .is_none()
        );
    }

    #[test]
    fn a_previews_bytes_must_be_its_size() {
        assert!(super::preview_fits(64, 48, 64 * 48 * 3));
        assert!(super::preview_fits(8192, 1, 8192 * 3));
        assert!(!super::preview_fits(64, 48, 64 * 48 * 3 - 1));
        assert!(
            !super::preview_fits(65536, 65536, 0),
            "the product wraps to 0 in 32 bits"
        );
        assert!(!super::preview_fits(0, 0, 0));
        assert!(!super::preview_fits(0, 5, 0));
        assert!(!super::preview_fits(8193, 1, 8193 * 3));
        assert!(!super::preview_fits(u32::MAX, u32::MAX, 3));
    }
}
