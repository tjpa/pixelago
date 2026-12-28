//! Playing a saved video: opened from a node's picture, the Inputs and Outputs browsers, or a run in Queue. Its file is
//! got from the engine first (`crate::transfers`).
//!
//! In the browser it plays in the viewer, by the page's own `<video>` (`crate::webvideo`), with its sound. The native
//! app has no video decoder: the file goes into a folder of the cache, and the program the desktop has for videos opens
//! it.

use egui::{RichText, vec2};
use pixelago_protocol::Feature;

use super::App;
use super::files::base_of;
use super::viewer::{Clip, Viewer};
use crate::theme;
use crate::transfers::Sink;

/// Whether videos play in this app (not in another program).
pub(super) const HERE: bool = cfg!(target_arch = "wasm32");

/// Where the native app puts the files it gives to the desktop's video player, and how long they stay (one may still
/// be open in it).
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
        if old && pixelago_protocol::file_kind(&name) == Some("video") {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

impl App {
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
        if HERE {
            let v = self.viewer_on(format!("{folder}/{name}"));
            v.clear();
            v.video = Some(Clip::Loading(0.0));
        } else {
            self.set_status(&format!("Opening {}…", base_of(name)), false);
        }
    }

    /// The video is here: the desktop's own player opens it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn play_outside(&mut self, at: &std::path::Path) {
        let name = at.file_name().unwrap_or_default().to_string_lossy().to_string();
        // (never anything but a video: what else a file is, a desktop might run)
        if pixelago_protocol::file_kind(&name) != Some("video") {
            self.set_status(&format!("{name} is not a video."), true);
            return;
        }
        match crate::dirs::open(at) {
            Ok(()) => self.set_status(&format!("Opened {name} in your video player."), false),
            Err(e) => self.set_status(&format!("Cannot open a video player: {e}"), true),
        }
    }

    /// The video is here: it plays in the viewer, if that still waits for it.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn play_here(&mut self, path: &str, bytes: Vec<u8>) {
        if let Some(v) = &mut self.viewer
            && v.waits_for(path)
        {
            crate::webvideo::show(&bytes, path);
            v.video = Some(Clip::Playing);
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
                    && v.video == Some(Clip::Playing)
                {
                    v.video = Some(Clip::Failed(
                        "This browser cannot play this video. Download it to play it in another program.".into(),
                    ));
                }
            }
            _ => {}
        }
        let waited = match &mut self.viewer {
            Some(v) => {
                if v.video != Some(Clip::Playing) {
                    crate::webvideo::hide();
                }
                // (its path in the folder, the folder left out)
                let path = v.path.split_once('/').map(|p| p.1.to_string());
                if let (Some(Clip::Loading(part)), Some(path)) = (&mut v.video, &path) {
                    *part = self.transfers.played_part(path);
                    Some(path.clone())
                } else {
                    None
                }
            }
            None => {
                crate::webvideo::hide();
                None
            }
        };
        self.transfers.forget_plays(waited.as_deref());
    }
}

impl Viewer {
    /// Whether the video `path` (in its folder) is the one waited for.
    fn waits_for(&self, path: &str) -> bool {
        matches!(self.video, Some(Clip::Loading(_))) && self.path.split_once('/').is_some_and(|p| p.1 == path)
    }
}

/// The video's place in the viewer's `view`: the page's player over it, or what is said until it plays.
pub(super) fn video_ui(ui: &egui::Ui, v: &Viewer, view: egui::Rect) {
    // (clear of the arrows at the sides, and of the status line at the foot)
    let at = view.shrink2(vec2(48.0, 0.0)).with_max_y(view.bottom() - 28.0);
    let said = match &v.video {
        #[cfg(target_arch = "wasm32")]
        Some(Clip::Playing) => return crate::webvideo::place(at, ui.ctx().zoom_factor()),
        Some(Clip::Loading(part)) => format!("Loading… {:.0}%", part * 100.0),
        Some(Clip::Failed(why)) => why.clone(),
        _ => return,
    };
    let g = egui::WidgetText::from(RichText::new(said).size(13.5).color(theme::text_body())).into_galley(
        ui,
        Some(egui::TextWrapMode::Wrap),
        at.width(),
        egui::TextStyle::Body,
    );
    ui.painter().galley(at.center() - g.size() / 2.0, g, theme::text_body());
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
        assert!(a.viewer.is_none(), "it plays in another program");
        a.view_node(3);
        assert_eq!(a.transfers.list.len(), 1, "asked for once");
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
    fn only_old_videos_are_deleted_from_the_players_folder() {
        let dir = std::env::temp_dir().join(format!("pixelago-play-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["a.mp4", ".b.webm.part", "notes.txt"] {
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
        assert_eq!(left, ["notes.txt"]);
        std::fs::remove_file(dir.join("notes.txt")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
