//! The link to the engine: its state in words (the button at the top right, and the panel behind it), and connecting
//! again by itself once an open connection drops, less and less often, until it is back or the person says otherwise.

use egui::RichText;

use super::App;
use crate::theme;

/// How the app stands with its engine.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Link {
    Connected,
    /// connected, but the engine has said nothing for a while
    Silent,
    /// the engine this app started is loading (natively)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Starting,
    Connecting,
    /// the connection dropped, and the app is trying to get it back
    Reconnecting,
    Off,
}

/// A connection that dropped and is being tried again.
pub(super) struct Again {
    /// the address it was to (another typed since: no more tries at this one, nor at one half typed)
    url: String,
    /// the tries made
    tries: u32,
}

/// A connection open at least this long (s) was a good one: after it drops, the tries begin quickly again. One
/// that drops sooner carries on with the longer waits, so an engine that keeps closing isn't asked every second.
const GOOD: f64 = 10.0;

const LOST: &str = "The connection to the engine was lost. Reconnecting…";

/// An engine that sends its machine's load once a second and says nothing for this long (s) is said not to respond, and
/// after `LOST_AFTER` its connection is taken for lost: one can break without either end being told (a network gone, a
/// computer asleep). An image or a piece of a file on a slow network holds up what comes after it, hence the room.
const SILENT: f64 = 10.0;
const LOST_AFTER: f64 = 30.0;

/// The same while this app sends a file: natively nothing is read until a frame is sent, and one may be 64 MB.
const LOST_SENDING: f64 = 180.0;

/// The longest a try at a dropped connection may take (s) before the next.
const TRY_FOR: f64 = 15.0;

/// The most counted between two looks (s): the app asleep, or its tab in the background, hears nothing, which says
/// nothing of the engine.
const LOOK: f64 = 2.0;

/// The wait before try number `tries` (from 0), in seconds.
fn wait(tries: u32) -> f64 {
    [1.0, 2.0, 4.0, 8.0, 15.0][tries.min(4) as usize]
}

impl App {
    pub(super) fn link(&self) -> Link {
        if self.connected {
            return if self.shell.quiet >= SILENT && !self.sending() {
                Link::Silent
            } else {
                Link::Connected
            };
        }
        if self.shell.again.is_some() {
            return Link::Reconnecting;
        }
        // (between two tries there is no connection, only the time of the next)
        #[cfg(not(target_arch = "wasm32"))]
        if self.shell.local.is_some() && (self.conn.is_some() || self.shell.retry_at.is_some()) {
            return Link::Starting;
        }
        if self.conn.is_some() {
            Link::Connecting
        } else {
            Link::Off
        }
    }

    /// Whether this app is sending the engine a file.
    fn sending(&self) -> bool {
        use crate::transfers::State;
        !self.uploads.is_empty()
            || !self.files.uploading.is_empty()
            || self
                .transfers
                .list
                .iter()
                .any(|t| t.is_put() && t.state == State::Running)
    }

    /// Each frame, after the engine's messages: how long it has said nothing, and what follows from that.
    pub(super) fn watch_link(&mut self, ctx: &egui::Context, now: f64) {
        let passed = (now - self.shell.counted_at).clamp(0.0, LOOK);
        self.shell.counted_at = now;
        let Some(conn) = &mut self.conn else { return };
        if conn.heard() {
            self.shell.quiet = 0.0;
        } else {
            self.shell.quiet += passed;
        }
        self.weigh_silence(now);
        if self.conn.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    fn weigh_silence(&mut self, now: f64) {
        if self.connected {
            // (an engine that has sent its load on this connection sends it each second; an older one never does)
            if self.system.is_none() {
                self.shell.quiet = 0.0;
            }
            let most = if self.sending() { LOST_SENDING } else { LOST_AFTER };
            if self.shell.quiet >= most {
                self.link_lost(now);
            }
        } else if self.shell.again.is_some() && self.shell.quiet >= TRY_FOR {
            self.disconnect();
            self.try_later(now);
        }
    }

    /// The connection opened.
    pub(super) fn link_opened(&mut self, now: f64) {
        self.connected = true;
        // (the nodes' files are asked for again: this engine's may differ; what they show stays until those come)
        for t in &mut self.tabs {
            t.node_pic.clear();
        }
        self.shell.retry_at = None;
        self.shell.opened_at = now;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.shell.ended = false;
        }
        if self.shell.again.take().is_some() {
            // (whichever workflow was shown as it dropped says so no more)
            for t in &mut self.tabs {
                if t.status == LOST {
                    t.status.clear();
                    t.error = false;
                }
            }
            self.set_status("Reconnected.", false);
        } else {
            self.shell.tries = 0;
            self.set_status("Connected.", false);
        }
    }

    /// An open connection dropped, by no one's wish here: try to get it back.
    pub(super) fn link_lost(&mut self, now: f64) {
        self.disconnect();
        // (this app's own engine stopped: that is said, with a button to start it again)
        #[cfg(not(target_arch = "wasm32"))]
        if self.shell.ended {
            return;
        }
        if now - self.shell.opened_at >= GOOD {
            self.shell.tries = 0;
        }
        self.shell.again = Some(Again {
            url: self.url.clone(),
            tries: self.shell.tries,
        });
        self.set_status(LOST, true);
        self.try_later(now);
    }

    /// A try at a dropped connection failed: the next one, later. False when no dropped connection is being tried.
    pub(super) fn try_later(&mut self, now: f64) -> bool {
        let Some(a) = &mut self.shell.again else { return false };
        self.shell.retry_at = Some(now + wait(a.tries));
        a.tries += 1;
        self.shell.tries = a.tries;
        true
    }

    /// Whether the address is no longer the dropped connection's.
    pub(super) fn went_elsewhere(&self) -> bool {
        self.shell.again.as_ref().is_some_and(|a| a.url != self.url)
    }

    /// Lets the engine go because the person asked to (or it can't be used): nothing is tried again.
    pub(super) fn let_go(&mut self) {
        self.shell.again = None;
        self.shell.retry_at = None;
        self.disconnect();
    }

    /// Whether "Start Engine" can help: there is one to start, none started, and the address is this machine's (the
    /// built-in engine runs nowhere else; a command in Preferences may).
    #[cfg(not(target_arch = "wasm32"))]
    fn offers_start(&self) -> bool {
        let rest = crate::conn::authority(&self.url);
        let host = rest.rsplit_once(':').map_or(rest, |(h, _)| h);
        self.shell.local.is_none()
            && self.can_start_engine()
            && (!self.shell.settings.engine_command.trim().is_empty()
                || matches!(host, "127.0.0.1" | "localhost" | "[::1]"))
    }

    /// The engine: its status, and behind a click its address and what can be done about it.
    pub(super) fn engine_status(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let link = self.link();
        let (label, dot) = match link {
            Link::Connected => (crate::conn::shown(&self.url).to_string(), theme::OK),
            Link::Silent => ("Engine not responding…".into(), theme::WARN),
            Link::Starting => ("Starting engine…".into(), theme::WARN),
            Link::Connecting => ("Connecting…".into(), theme::WARN),
            Link::Reconnecting => ("Reconnecting…".into(), theme::WARN),
            Link::Off => ("Engine not connected".into(), theme::ERR),
        };
        let color = if link == Link::Off {
            theme::text()
        } else {
            theme::muted()
        };
        ui.menu_button(RichText::new(label).color(color).small(), |ui| {
            self.engine_panel(ui, ctx, link);
        });
        theme::dot(ui, dot, 3.5);
    }

    fn engine_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, link: Link) {
        ui.label(RichText::new("Engine address").color(theme::faint()).small());
        ui.add(
            egui::TextEdit::singleline(&mut self.url)
                .margin(crate::theme::FIELD_MARGIN)
                .desired_width(220.0),
        );
        if matches!(link, Link::Connected | Link::Silent) && !self.engine.is_empty() {
            ui.label(RichText::new(&self.engine).color(theme::faint()).small());
        }
        ui.horizontal(|ui| {
            // (a menu's style leaves its buttons no frame until hovered, as if they were labels)
            ui.set_style(ui.ctx().global_style());
            match link {
                Link::Connected | Link::Connecting => {
                    if ui.button("Disconnect").clicked() {
                        self.let_go();
                        self.set_status("Disconnected.", false);
                        ui.close();
                    }
                }
                Link::Starting =>
                {
                    #[cfg(not(target_arch = "wasm32"))]
                    if ui.button("Stop Engine").clicked() {
                        self.stop_engine();
                        ui.close();
                    }
                }
                Link::Silent => {
                    if ui.add(theme::primary("Reconnect")).clicked() {
                        self.connect_now(ctx);
                        ui.close();
                    }
                    if ui.button("Disconnect").clicked() {
                        self.let_go();
                        self.set_status("Disconnected.", false);
                        ui.close();
                    }
                }
                Link::Reconnecting => {
                    if ui.add(theme::primary("Connect Now")).clicked() {
                        self.connect_now(ctx);
                        ui.close();
                    }
                    if ui.button("Stop Trying").clicked() {
                        self.let_go();
                        self.set_status("Disconnected.", false);
                        ui.close();
                    }
                }
                Link::Off => {
                    #[cfg(not(target_arch = "wasm32"))]
                    let start = self.offers_start();
                    #[cfg(target_arch = "wasm32")]
                    let start = false;
                    #[cfg(not(target_arch = "wasm32"))]
                    if start && ui.add(theme::primary("Start Engine")).clicked() {
                        let now = ui.input(|i| i.time);
                        self.start_engine(now);
                        ui.close();
                    }
                    let connect = if start {
                        egui::Button::new("Connect")
                    } else {
                        theme::primary("Connect")
                    };
                    if ui.add(connect).clicked() {
                        self.connect_now(ctx);
                        ui.close();
                    }
                }
            }
        });
    }

    /// Connects at once, as asked: to the address as it is now, whatever was being tried.
    pub(super) fn connect_now(&mut self, ctx: &egui::Context) {
        if self.went_elsewhere() {
            self.shell.again = None;
        }
        self.shell.retry_at = None;
        self.disconnect();
        self.connect(ctx);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::app::{Test, shell::Shell};
    use crate::conn::Incoming;
    use crate::settings::Settings;

    fn app() -> App {
        App::with(
            Shell::with(Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        )
    }

    fn lose(a: &mut App, opened: f64, lost: f64) {
        let ctx = egui::Context::default();
        a.handle_one(&ctx, opened, Incoming::Opened);
        assert_eq!(a.link(), Link::Connected);
        assert!(a.handle_one(&ctx, lost, Incoming::Closed));
    }

    #[test]
    fn a_dropped_connection_is_tried_again_ever_less_often_until_it_is_back() {
        let (ctx, mut a) = (egui::Context::default(), app());
        lose(&mut a, 0.0, 100.0);
        assert_eq!(a.link(), Link::Reconnecting);
        assert!(a.tab().error);
        let mut now = 100.0;
        for w in [1.0, 2.0, 4.0, 8.0, 15.0, 15.0] {
            assert_eq!(a.shell.retry_at, Some(now + w));
            now += w;
            // (that try finds no engine: said once, not each time)
            a.handle_one(&ctx, now, Incoming::Error("refused".into()));
            assert_eq!(a.link(), Link::Reconnecting);
            assert_eq!(a.tab().status, LOST);
        }
        a.handle_one(&ctx, now, Incoming::Opened);
        assert_eq!((a.link(), a.shell.retry_at), (Link::Connected, None));
        assert_eq!(a.tab().status, "Reconnected.");
        assert!(!a.tab().error);
    }

    #[test]
    fn an_engine_that_keeps_closing_is_not_asked_every_second() {
        let mut a = app();
        lose(&mut a, 0.0, 100.0);
        assert_eq!(a.shell.retry_at, Some(101.0));
        lose(&mut a, 101.0, 101.1);
        assert_eq!(a.shell.retry_at, Some(103.1));
        lose(&mut a, 103.1, 103.2);
        assert_eq!(a.shell.retry_at, Some(107.2));
        // (a good while open: quickly again)
        lose(&mut a, 107.2, 200.0);
        assert_eq!(a.shell.retry_at, Some(201.0));
    }

    fn load() -> Incoming {
        let system = pixelago_protocol::SystemStats::default();
        Incoming::Msg(pixelago_protocol::ServerMsg::System { system }, None)
    }

    #[test]
    fn an_engine_gone_silent_is_said_so_then_its_connection_is_tried_again() {
        let (ctx, mut a) = (egui::Context::default(), app());
        a.handle_one(&ctx, 0.0, Incoming::Opened);
        // (one that never sent its load says nothing by its silence)
        a.shell.quiet = 100.0;
        a.weigh_silence(100.0);
        assert_eq!((a.link(), a.shell.quiet), (Link::Connected, 0.0));
        a.handle_one(&ctx, 100.0, load());
        for (quiet, link) in [(9.0, Link::Connected), (10.0, Link::Silent), (29.0, Link::Silent)] {
            a.shell.quiet = quiet;
            a.weigh_silence(100.0 + quiet);
            assert_eq!(a.link(), link, "{quiet}");
        }
        // (sending a file: longer, and not said, as nothing is read meanwhile)
        a.uploads.insert(1, (a.here(), 1));
        a.shell.quiet = 60.0;
        a.weigh_silence(160.0);
        assert_eq!(a.link(), Link::Connected);
        a.uploads.clear();
        a.weigh_silence(160.0);
        assert_eq!((a.link(), a.shell.retry_at), (Link::Reconnecting, Some(161.0)));
        assert_eq!(a.tab().status, LOST);
    }

    #[test]
    fn a_try_that_hears_nothing_gives_way_to_the_next() {
        let mut a = app();
        lose(&mut a, 0.0, 100.0);
        a.shell.quiet = 14.0;
        a.weigh_silence(115.0);
        assert_eq!(a.shell.retry_at, Some(101.0));
        a.shell.quiet = 15.0;
        a.weigh_silence(116.0);
        assert_eq!((a.link(), a.shell.retry_at), (Link::Reconnecting, Some(118.0)));
    }

    /// A real connection to an engine that opens it, sends its load once, then nothing: heard, then counted silent,
    /// with time the app slept through not counted.
    #[test]
    fn silence_is_counted_only_while_the_app_looks() {
        let engine = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", engine.local_addr().unwrap());
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let served = std::thread::spawn(move || {
            let mut ws = tungstenite::accept(engine.accept().unwrap().0).unwrap();
            let system = pixelago_protocol::SystemStats::default();
            let m = serde_json::to_string(&pixelago_protocol::ServerMsg::System { system }).unwrap();
            ws.send(tungstenite::Message::Text(m)).unwrap();
            let _ = wait.recv();
        });
        let (ctx, mut a) = (egui::Context::default(), app());
        a.url = url;
        a.connect(&ctx);
        for _ in 0..500 {
            a.handle(&ctx, 0.0);
            a.watch_link(&ctx, 0.0);
            if a.system.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(a.system.is_some());
        // an hour asleep
        a.watch_link(&ctx, 3600.0);
        assert_eq!((a.link(), a.shell.quiet), (Link::Connected, 2.0));
        for t in 1..=9 {
            a.watch_link(&ctx, 3600.0 + f64::from(t));
        }
        assert_eq!(a.link(), Link::Silent);
        for t in 10..=28 {
            a.watch_link(&ctx, 3600.0 + f64::from(t));
        }
        assert_eq!(a.link(), Link::Reconnecting);
        done.send(()).unwrap();
        served.join().unwrap();
    }

    /// An image chosen with no engine to take it is not shown on its node, nor one whose upload a drop cut short.
    #[test]
    fn a_node_shows_no_image_the_engine_did_not_get() {
        let (ctx, mut a) = (egui::Context::default(), app());
        a.upload_to(&ctx, a.here(), 1, "a.png", vec![0], Some(([1, 1], &[0; 4])));
        assert!(a.tab().canvas.pictures.is_empty() && a.tab().error);
        a.handle_one(&ctx, 0.0, Incoming::Opened);
        a.picture(&ctx, 1, [1, 1], &[0; 4], None);
        a.uploads.insert(5, (a.here(), 1));
        assert!(!a.tab().canvas.pictures.is_empty());
        a.handle_one(&ctx, 50.0, Incoming::Closed);
        assert!(a.tab().canvas.pictures.is_empty());
    }

    #[test]
    fn letting_go_or_another_address_ends_the_tries() {
        let mut a = app();
        lose(&mut a, 0.0, 100.0);
        assert!(!a.went_elsewhere());
        a.url = "ws://127.0.0.1:12".into();
        assert!(a.went_elsewhere());
        a.let_go();
        assert_eq!((a.link(), a.shell.retry_at), (Link::Off, None));
        // (a first connection that fails is not a dropped one)
        a.handle_one(&egui::Context::default(), 0.0, Incoming::Error("refused".into()));
        assert_eq!(a.link(), Link::Off);
    }

    /// The app's own engine having stopped is said as such, with its button; nothing is tried behind it.
    #[test]
    fn an_engine_of_the_apps_own_that_stopped_is_not_tried_again() {
        let (ctx, mut a) = (egui::Context::default(), app());
        a.handle_one(&ctx, 0.0, Incoming::Opened);
        a.shell.ended = true;
        a.handle_one(&ctx, 50.0, Incoming::Closed);
        assert_eq!((a.link(), a.shell.retry_at), (Link::Off, None));
    }

    /// A Load image node keeps its picture while the engine is away, and asks for it again once it is back.
    #[test]
    fn a_nodes_picture_stays_through_a_dropped_connection() {
        let (ctx, mut a) = (egui::Context::default(), app());
        let catalog = r#"[{"type":"LoadImage","title":"Load image","output":false,"outputs":[],
            "inputs":[{"name":"image","kind":"text","folder":"input","image":true}]}]"#;
        a.take_catalog(serde_json::from_str(catalog).unwrap());
        let id = a.tabs[a.cur].graph.add("LoadImage", egui::pos2(0.0, 0.0), &a.cat);
        let file = pixelago_protocol::Input::Text("a.png".into());
        a.tabs[a.cur].graph.nodes[0].lits.insert("image".into(), file);
        let mut png = Vec::new();
        image::RgbaImage::new(2, 2)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let max = crate::app::gallery::NODE_PIC;
        // (wanted before there is a connection: asked for once there is one, not taken for asked)
        a.input_pictures();
        for (opened, lost) in [(0.0, 100.0), (101.0, 200.0)] {
            a.handle_one(&ctx, opened, Incoming::Opened);
            a.input_pictures();
            assert!(a.gallery.asked_for("input", "a.png"));
            a.on_image_data(&ctx, "input".into(), "a.png".into(), max, png.clone());
            a.input_pictures();
            assert_eq!(a.tab().node_pic.get(&id).map(String::as_str), Some("a.png"));
            a.handle_one(&ctx, lost, Incoming::Closed);
            // (what `connect` does)
            a.gallery = Default::default();
            a.input_pictures();
            let tex = a.tab().canvas.pictures[&id].tex;
            assert!(
                ctx.tex_manager().read().meta(tex).is_some(),
                "its texture is still there"
            );
        }
    }

    #[test]
    fn a_picture_opened_by_name_says_so_once_it_is_here() {
        let (ctx, mut a) = (egui::Context::default(), app());
        let mut png = Vec::new();
        image::RgbaImage::new(2, 2)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        for (said, then) in [("Opening a.png…", "Opened a.png."), ("Queued.", "Queued.")] {
            a.open_image("output", "sub/a.png");
            assert_eq!(a.tab().status, "Opening a.png…");
            a.set_status(said, false);
            a.on_image_data(&ctx, "output".into(), "sub/a.png".into(), 0, png.clone());
            assert!(a.tab().image.is_some());
            assert_eq!(a.tab().status, then);
        }
    }
}
