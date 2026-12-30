//! Playing a saved video: opened from a node's picture, the Inputs and Outputs browsers, or a run in Queue. Its file is
//! got from the engine first (`crate::transfers`).
//!
//! It plays in the viewer, with its sound: in the browser by the page's own `<video>` (`crate::webvideo`), in the native
//! app by its own player (`crate::clip`). The native app puts the file into a folder of the cache, and gives it to the
//! program the desktop has for videos where the preferences say so, or where it is of a kind its own player does not
//! play.

use egui::{RichText, vec2};
use pixelago_protocol::Feature;

use super::App;
use super::files::base_of;
use super::viewer::{Clip, Viewer};
use crate::theme;
use crate::transfers::Sink;

/// What plays a video in the viewer.
#[cfg(not(target_arch = "wasm32"))]
pub(super) type Playing = crate::clip::Player;
#[cfg(target_arch = "wasm32")]
pub(super) struct Playing;

#[cfg(target_arch = "wasm32")]
impl Playing {
    pub fn toggle(&self) {
        crate::webvideo::toggle();
    }
}

/// How long the native app keeps the files of videos played (one may still be open in the desktop's player).
#[cfg(not(target_arch = "wasm32"))]
const KEPT: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// Deletes the videos in `dir` that were put there over `kept` ago.
#[cfg(not(target_arch = "wasm32"))]
fn forget_old(dir: &std::path::Path, kept: std::time::Duration) {
    let Ok(files) = std::fs::read_dir(dir) else { return };
    for f in files.flatten() {
        let old = (f.metadata().and_then(|m| m.modified()).ok())
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|t| t > kept);
        let name = f.file_name().to_string_lossy().trim_end_matches(".part").to_string();
        if old && matches!(pixelago_protocol::file_kind(&name), Some("video" | "audio" | "text")) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

impl App {
    /// Whether videos play in this app (not in another program).
    pub(super) fn plays_here(&self) -> bool {
        cfg!(target_arch = "wasm32") || !self.shell.settings.videos_outside
    }

    /// Whether the engine can answer with a picture for the file `name`: any image, and a video from protocol 25.
    pub(super) fn has_picture(&self, name: &str) -> bool {
        pixelago_protocol::file_kind(name) != Some("video")
            || pixelago_protocol::supports(self.protocol, Feature::Videos)
    }

    /// Plays a video of the input or output folder once it is here.
    pub(super) fn play_video(&mut self, folder: &str, name: &str) {
        if !self.transfers_supported() {
            let why = if self.connected {
                "This engine is too old to send videos."
            } else {
                "Not connected: the video cannot be played."
            };
            self.set_status(why, true);
            return;
        }
        #[cfg(target_arch = "wasm32")]
        let sink = Sink::Memory(Vec::new());
        #[cfg(not(target_arch = "wasm32"))]
        let sink = {
            let dir = crate::dirs::pixelago_cache().join("play");
            forget_old(&dir, KEPT);
            Sink::Path {
                to: dir.join(base_of(name)),
                free: true,
                file: None,
            }
        };
        if !self.transfers.play(folder, name, sink) {
            let file = base_of(name);
            self.set_status(&format!("{file} is being downloaded: play it once it is here."), true);
            return;
        }
        if self.plays_here() {
            let v = self.viewer_on(format!("{folder}/{name}"));
            v.clear();
            v.video = Some(Clip::Loading(0.0));
        } else {
            self.set_status(&format!("Opening {}…", base_of(name)), false);
        }
    }

    /// Opens a sound or a text of the input or output folder in the desktop's own program for it, once it is here; the
    /// browser downloads it.
    pub(super) fn open_outside(&mut self, folder: &str, name: &str) {
        #[cfg(target_arch = "wasm32")]
        if !self.download_original(&format!("{folder}/{name}")) {
            self.set_status("Not connected: the file cannot be downloaded.", true);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !self.transfers_supported() {
                self.set_status("Not connected: the file cannot be opened.", true);
                return;
            }
            let dir = crate::dirs::pixelago_cache().join("play");
            forget_old(&dir, KEPT);
            let sink = Sink::Path {
                to: dir.join(base_of(name)),
                free: true,
                file: None,
            };
            let file = base_of(name);
            match self.transfers.play(folder, name, sink) {
                true => self.set_status(&format!("Opening {file}…"), false),
                false => self.set_status(&format!("{file} is being downloaded: open it once it is here."), true),
            }
        }
    }

    /// The video `path` (in its folder) is here, at `at`: it plays in the viewer, if that still waits for it, or in the
    /// desktop's own player.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn play_file(&mut self, path: &str, at: &std::path::Path) {
        if !self.plays_here() || pixelago_protocol::file_kind(path) != Some("video") {
            return self.play_outside(at, None);
        }
        let Some(v) = self.viewer.as_mut().filter(|v| v.waits_for(path)) else {
            return;
        };
        v.video = Some(Clip::Here(at.into()));
    }

    /// The video is here: the desktop's own player opens it. `why`: this app's does not play it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn play_outside(&mut self, at: &std::path::Path, why: Option<&str>) {
        let name = at.file_name().unwrap_or_default().to_string_lossy().to_string();
        // (never anything but these: what else a file is, a desktop might run)
        let player = match pixelago_protocol::file_kind(&name) {
            Some("video") => "video player",
            Some("audio") => "music player",
            Some("text") => "text editor",
            _ => return self.set_status(&format!("{name} is not a video, a sound or a text."), true),
        };
        match crate::dirs::open(at) {
            Ok(()) => {
                let why = why.map_or(String::new(), |w| format!(" Pixelago does not play it: {w}."));
                self.set_status(&format!("Opened {name} in your {player}.{why}"), false)
            }
            Err(e) => self.set_status(&format!("Cannot open a {player}: {e}"), true),
        }
    }

    /// The video is here: it plays in the viewer, if that still waits for it.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn play_here(&mut self, path: &str, bytes: Vec<u8>) {
        if let Some(v) = &mut self.viewer
            && v.waits_for(path)
        {
            crate::webvideo::show(&bytes, path);
            v.video = Some(Clip::Playing(Playing));
        }
    }

    /// The video did not come: said where it would play.
    pub(super) fn play_failed(&mut self, path: &str, why: String) {
        self.transfers.forget_failed_plays();
        let name = base_of(path);
        match &mut self.viewer {
            Some(v) if v.waits_for(path) => v.video = Some(Clip::Failed(format!("Cannot play {name}: {why}"))),
            _ => self.set_status(&format!("Cannot play {name}: {why}"), true),
        }
    }

    /// Saves a video out of the app; `path`: "output/<name>" or "input/<name>".
    pub(super) fn download_video(&mut self, path: &str) {
        if !self.download_original(path) {
            self.set_status("Not connected: the video cannot be downloaded.", true);
        }
    }

    /// Each frame: what the page's player says, and no video playing or on its way that the viewer does not show.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn player_frame(&mut self, ctx: &egui::Context) {
        crate::webvideo::wake_with(ctx);
        match crate::webvideo::said() {
            Some(crate::webvideo::Said::Close) if self.viewer.as_ref().is_some_and(|v| v.video.is_some()) => {
                self.viewer = None;
            }
            Some(crate::webvideo::Said::Failed) => {
                if let Some(v) = &mut self.viewer
                    && matches!(v.video, Some(Clip::Playing(_)))
                {
                    v.video = Some(Clip::Failed(
                        "This browser cannot play this video. Download it to play it in another program.".into(),
                    ));
                }
            }
            _ => {}
        }
        if !(self.viewer.as_ref()).is_some_and(|v| matches!(v.video, Some(Clip::Playing(_)))) {
            crate::webvideo::hide();
        }
        self.plays_awaited();
    }

    /// Each frame: what the player in the viewer has come to, and no video on its way that the viewer does not show.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn player_frame(&mut self, ctx: &egui::Context) {
        let volume = self.shell.settings.video_volume;
        let failed = self.viewer.as_mut().and_then(|v| {
            if let Some(Clip::Here(at)) = &v.video {
                match crate::clip::Player::open(at, ctx, volume) {
                    Ok(p) => v.video = Some(Clip::Playing(p)),
                    Err(why) => return Some((at.clone(), why)),
                }
            }
            match &mut v.video {
                Some(Clip::Playing(p)) => p.frame(ctx).err().map(|why| (p.path().to_path_buf(), why)),
                _ => None,
            }
        });
        if let Some((at, why)) = failed {
            self.viewer = None;
            self.play_outside(&at, Some(&why));
        }
        if self.plays_here() {
            self.plays_awaited();
        }
    }

    /// How much of the video the viewer waits for is here; one it does not wait for any more is not got.
    fn plays_awaited(&mut self) {
        let mut waited = None;
        if let Some(v) = &mut self.viewer
            && let (Some(Clip::Loading(part)), Some((_, path))) = (&mut v.video, v.path.split_once('/'))
        {
            // (its path in the folder, the folder left out)
            *part = self.transfers.played_part(path);
            waited = Some(path.to_string());
        }
        self.transfers.forget_plays(waited.as_deref());
    }
}

impl Viewer {
    /// Whether the video `path` (in its folder) is the one waited for.
    fn waits_for(&self, path: &str) -> bool {
        matches!(self.video, Some(Clip::Loading(_))) && self.path.split_once('/').is_some_and(|p| p.1 == path)
    }
}

/// The video's place in the viewer's `view`: its player, or what is said until it plays. Answers whether the volume was
/// set, to be kept.
pub(super) fn video_ui(ui: &mut egui::Ui, v: &mut Viewer, view: egui::Rect, volume: &mut f32) -> bool {
    // (clear of the arrows at the sides, and of the status line at the foot)
    let at = view.shrink2(vec2(48.0, 0.0)).with_max_y(view.bottom() - 28.0);
    let said = match &mut v.video {
        #[cfg(target_arch = "wasm32")]
        Some(Clip::Playing(_)) => {
            let _ = volume;
            crate::webvideo::place(at, ui.ctx().zoom_factor());
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        Some(Clip::Playing(p)) => return playing_ui(ui, p, at, volume),
        Some(Clip::Loading(part)) => format!("Loading… {:.0}%", *part * 100.0),
        Some(Clip::Failed(why)) => why.clone(),
        _ => return false,
    };
    let g = egui::WidgetText::from(RichText::new(said).size(13.5).color(theme::text_body())).into_galley(
        ui,
        Some(egui::TextWrapMode::Wrap),
        at.width(),
        egui::TextStyle::Body,
    );
    ui.painter().galley(at.center() - g.size() / 2.0, g, theme::text_body());
    false
}

/// The height of the row under a video.
#[cfg(not(target_arch = "wasm32"))]
const ROW: f32 = 36.0;

/// A time as minutes and seconds.
#[cfg(not(target_arch = "wasm32"))]
fn clock(t: f64) -> String {
    let s = t as u64;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

/// The picture of a video that plays, and under it: play or stop, where it is, and how loud.
#[cfg(not(target_arch = "wasm32"))]
fn playing_ui(ui: &mut egui::Ui, p: &mut Playing, at: egui::Rect, volume: &mut f32) -> bool {
    use crate::icons::{Icon, paint};
    use egui::{Rect, Sense, Vec2, pos2};
    let room = at.with_max_y(at.bottom() - ROW);
    let size = p.picture().map_or(Vec2::ZERO, |t| t.size_vec2());
    // (as large as there is room for, like the browser's; a small one no larger than it is)
    let ppp = ui.ctx().pixels_per_point();
    let zoom = ((room.width() / size.x).min(room.height() / size.y)).min(1.0 / ppp);
    let shown = if size == Vec2::ZERO {
        room
    } else {
        Rect::from_center_size(room.center(), size * zoom)
    };
    if let Some(t) = p.picture() {
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(t.id(), shown, whole, egui::Color32::WHITE);
        if ui.interact(shown, ui.id().with("video"), Sense::click()).clicked() {
            p.toggle();
        }
    }
    let wide = shown.width().clamp(420.0f32.min(at.width()), at.width());
    let row = Rect::from_center_size(pos2(at.center().x, shown.bottom() + ROW / 2.0 + 2.0), vec2(wide, ROW));
    // (a press beside its controls is not one beside the video)
    ui.interact(row, ui.id().with("video row"), Sense::click_and_drag());
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let ui = &mut ui;
    let button = |ui: &mut egui::Ui, icon: Icon, tip: &str| {
        let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
        let color = if resp.hovered() {
            theme::text()
        } else {
            theme::text_body()
        };
        paint(ui.painter(), r.center(), icon, color, 16.0);
        resp.on_hover_text(tip).clicked()
    };
    let (icon, tip) = if p.plays() {
        (Icon::Pause, "Pause (Space)")
    } else {
        (Icon::Play, "Play (Space)")
    };
    if button(ui, icon, tip) {
        p.toggle();
    }
    let length = p.length();
    let now = p.held.map_or_else(|| p.now(), |h| h.0);
    let time = format!("{} / {}", clock(now), clock(length));
    ui.label(RichText::new(time).monospace().size(12.0).color(theme::text_body()));
    // (what stands right of the slider: the loudspeaker and its own slider)
    let right = if p.has_sound() {
        28.0 + 70.0 + 3.0 * ui.spacing().item_spacing.x
    } else {
        0.0
    };
    ui.spacing_mut().slider_width = (ui.available_width() - right - ui.spacing().item_spacing.x).max(40.0);
    let mut t = now;
    let r = ui.add(
        egui::Slider::new(&mut t, 0.0..=length)
            .show_value(false)
            .trailing_fill(true),
    );
    if r.drag_started() || (r.changed() && p.held.is_none()) {
        p.held = Some((t, p.plays()));
        p.play(false);
    }
    if r.changed() {
        p.held = p.held.map(|h| (t, h.1));
        p.seek(t);
    }
    if !r.dragged()
        && let Some((_, played)) = p.held.take()
    {
        p.play(played);
    }
    if !p.has_sound() {
        if let Some(why) = p.no_sound() {
            ui.label("").on_hover_text(why);
        }
        return false;
    }
    let was = *volume;
    let (icon, tip) = if was > 0.0 {
        (Icon::Loud, "Mute")
    } else {
        (Icon::Silent, "Unmute")
    };
    if button(ui, icon, tip) {
        *volume = if was > 0.0 { 0.0 } else { 1.0 };
    }
    ui.spacing_mut().slider_width = 70.0;
    let clicked = *volume != was;
    let slider = egui::Slider::new(volume, 0.0..=1.0);
    let r = ui.add(slider.show_value(false).trailing_fill(true));
    let set = clicked || r.drag_stopped() || (r.changed() && !r.dragged());
    r.on_hover_text("Volume");
    if *volume != was {
        p.set_volume(*volume);
    }
    set
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::app::{Test, shell::Shell};

    fn app() -> App {
        App::with(
            Shell::with(crate::settings::Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        )
    }

    /// A sound or a text opens in the desktop's own program, and is got whatever the viewer shows; nothing else is.
    #[test]
    fn a_sound_or_a_text_opens_outside() {
        let mut a = app();
        a.view_file("output", "a.flac");
        assert!(a.tab().status.starts_with("Not connected"));
        (a.connected, a.protocol) = (true, pixelago_protocol::PROTOCOL);
        a.view_file("output", "s/a.flac");
        assert_eq!(a.tab().status, "Opening a.flac…");
        assert!(a.viewer.is_none() && a.transfers.list.len() == 1);
        a.transfers.forget_plays(None);
        assert_eq!(a.transfers.list.len(), 1);
        a.play_file("run.sh", std::path::Path::new("run.sh"));
        assert_eq!(a.tab().status, "run.sh is not a video, a sound or a text.");
    }

    /// A video a run saved: its first frame on the node with its size and length, offered to play and to download.
    #[test]
    fn a_saved_video_is_on_its_node_to_play() {
        let (ctx, mut a) = (egui::Context::default(), app());
        let video = crate::conn::Incoming::Video {
            node: 3,
            name: "clips/a_1.mp4".into(),
            size: [1344, 768],
            secs: 124.0 / 24.0,
            jpeg: crate::ICON.to_vec(),
        };
        a.handle_one(&ctx, 0.0, video);
        let p = a.tab().canvas.pictures[&3];
        assert_eq!(p.said().as_deref(), Some("1344 × 768 · 5.2 s"));
        assert_eq!(a.tab().status, "Saved a_1.mp4.");
        a.node_views();
        let v = a.tab().canvas.views[&3];
        assert!(v.video && !v.view && !v.download, "not connected: it is on the engine");
        a.view_node(3);
        assert!(a.tab().status.starts_with("Not connected"));
        (a.connected, a.protocol) = (true, pixelago_protocol::PROTOCOL);
        a.node_views();
        let v = a.tab().canvas.views[&3];
        assert!(v.video && v.view && v.download);
        a.view_node(3);
        let t = &a.transfers.list[0];
        assert_eq!(
            (t.root.as_str(), t.path.as_str(), t.play),
            ("output", "clips/a_1.mp4", true)
        );
        let waits = |a: &App| a.viewer.as_ref().is_some_and(|v| v.waits_for("clips/a_1.mp4"));
        assert!(waits(&a), "the viewer is open for it");
        a.view_node(3);
        assert_eq!(a.transfers.list.len(), 1, "asked for once");
    }

    /// The preference sends videos to the desktop's player, and the viewer stays shut.
    #[test]
    fn videos_can_play_in_another_program() {
        let mut a = app();
        (a.connected, a.protocol) = (true, pixelago_protocol::PROTOCOL);
        a.shell.settings.videos_outside = true;
        a.play_video("output", "a.mp4");
        assert!(a.viewer.is_none() && a.transfers.list[0].play);
        a.player_frame(&egui::Context::default());
        assert_eq!(a.transfers.list.len(), 1, "it still comes");
        assert_eq!(a.tab().status, "Opening a.mp4…");
    }

    /// Here, it plays in the viewer that waits for it, and in no other.
    #[test]
    fn a_video_plays_in_the_viewer() {
        let (ctx, mut a) = (egui::Context::default(), app());
        (a.connected, a.protocol) = (true, pixelago_protocol::PROTOCOL);
        let file = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/video/steps.mp4"));
        a.play_video("output", "a.mp4");
        a.play_file("b.mp4", file);
        a.player_frame(&ctx);
        assert!(a.viewer.as_ref().unwrap().waits_for("a.mp4"));
        a.play_file("a.mp4", file);
        a.player_frame(&ctx);
        assert!(matches!(a.viewer.as_ref().unwrap().video, Some(Clip::Playing(_))));
        // (closed: one that comes after is not opened)
        a.viewer = None;
        a.play_file("a.mp4", file);
        assert!(a.viewer.is_none());
    }

    #[test]
    fn times_are_minutes_and_seconds() {
        assert_eq!(
            [0.0, 9.99, 65.0, 3725.0].map(clock),
            ["0:00", "0:09", "1:05", "1:02:05"]
        );
    }

    /// One that fails is forgotten, not left among the downloads; one being downloaded is not got twice.
    #[test]
    fn a_video_that_does_not_come_is_said_and_forgotten() {
        let mut a = app();
        (a.connected, a.protocol) = (true, pixelago_protocol::PROTOCOL);
        a.play_video("output", "a.mp4");
        a.play_video("output", "b.mp4");
        a.transfers.list[0].state = crate::transfers::State::Failed("it is gone".into());
        a.play_failed("a.mp4", "it is gone".into());
        assert_eq!(a.transfers.list.len(), 1, "the other still comes");
        a.transfers.list.clear();
        assert_eq!(a.tab().status, "Cannot play a.mp4: it is gone");
        assert!(a.download_original("output/a.mp4"));
        a.play_video("output", "a.mp4");
        assert_eq!(a.transfers.list.len(), 1);
        assert!(!a.transfers.list[0].play);
    }

    #[test]
    fn only_old_files_it_opened_are_deleted_from_the_players_folder() {
        let dir = std::env::temp_dir().join(format!("pixelago-play-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["a.mp4", ".b.webm.part", "notes.json"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        forget_old(&dir, KEPT);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        std::thread::sleep(std::time::Duration::from_millis(20));
        forget_old(&dir, std::time::Duration::from_millis(5));
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|f| f.file_name())
            .collect();
        assert_eq!(left, ["notes.json"]);
        std::fs::remove_file(dir.join("notes.json")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
