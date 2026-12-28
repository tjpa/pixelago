//! One workflow tab's state: everything that belongs to one open graph. `App` keeps the open tabs in a list and
//! reaches the one it works on through `tab()` / `tab_mut()` (the one shown, or while a job's message is applied,
//! that job's); switching tabs changes which one that is and copies nothing. What every tab shares (the engine, the
//! catalog, the queue, the settings, the canvas's shared state in `canvas::Shared`) stays in `App`.

use std::collections::HashMap;

use egui::TextureHandle;

use super::doc;
use crate::canvas::Canvas;
use crate::editor::EGraph;

pub struct TabState {
    /// the tab's number (stays with it as it moves along the strip; jobs and uploads name their tab by it)
    pub id: u64,
    pub graph: EGraph,
    /// the canvas: its view, selection and marks of runs
    pub canvas: Canvas,
    /// the JSON tab's text, and whether it was edited since it was made from the graph
    pub graph_text: String,
    pub json_dirty: bool,
    /// undo and redo
    pub history: doc::History,
    /// the file name and the graph as last saved or opened
    pub doc: doc::Doc,
    /// the pictures on nodes (previews, images), kept alive here
    pub textures: HashMap<u32, TextureHandle>,
    /// the file each node's picture shows (the gallery's)
    pub node_pic: HashMap<u32, String>,
    /// those pictures' textures, kept while the nodes show them (the gallery starts afresh with each connection)
    pub node_pic_tex: HashMap<u32, TextureHandle>,
    /// the image each node's last run saved: where the engine put it, and the file itself (to view and to save)
    pub node_files: HashMap<u32, (String, std::sync::Arc<Vec<u8>>)>,
    /// the video each node's last run saved: its name in the output folder
    pub node_videos: HashMap<u32, String>,
    /// what each Compare images node was last sent: its images' files, A and B
    pub compared: HashMap<u32, [Option<std::sync::Arc<Vec<u8>>>; 2]>,
    /// B's small copy on those nodes, kept alive here (A's is the node's picture)
    pub compared_tex: HashMap<u32, TextureHandle>,
    /// the last image a job of this tab made, its size and its name
    pub image: Option<(TextureHandle, [usize; 2], String)>,
    /// the shown image's file name and PNG (for "Use as input")
    pub image_png: Option<(String, std::sync::Arc<Vec<u8>>)>,
    /// the image's texture was freed (the graphics card failed: `gpu`), to be made again from `image_png`
    pub image_freed: bool,
    /// the job's nodes as they finish: title, and seconds (None: from the cache)
    pub times: Vec<(String, Option<f64>)>,
    /// the job's progress (step, steps), and when it started (app time)
    pub progress: Option<(u32, u32)>,
    pub started: f64,
    /// the status bar's text while this tab is shown, and whether it is an error
    pub status: String,
    pub error: bool,
    /// when this tab's last job ended (app time)
    pub ended: f64,
    /// how Run runs for this tab: once, live or repeating
    pub run_mode: super::run_modes::ModeState,
    /// just opened: the models it lacks are still to be looked for (once the engine's lists are known)
    pub look_for_models: bool,
}

impl TabState {
    pub fn new(id: u64) -> TabState {
        TabState {
            id,
            graph: EGraph::default(),
            canvas: Canvas::default(),
            graph_text: String::new(),
            json_dirty: false,
            history: Default::default(),
            doc: Default::default(),
            textures: HashMap::new(),
            node_pic: HashMap::new(),
            node_pic_tex: HashMap::new(),
            node_files: HashMap::new(),
            node_videos: HashMap::new(),
            compared: HashMap::new(),
            compared_tex: HashMap::new(),
            image: None,
            image_png: None,
            image_freed: false,
            times: Vec::new(),
            progress: None,
            started: 0.0,
            status: String::new(),
            error: false,
            ended: 0.0,
            run_mode: Default::default(),
            look_for_models: false,
        }
    }

    /// Changes would be lost by closing it: unsaved changes to a named graph, or to an untitled one with nodes.
    pub fn unsaved(&self) -> bool {
        self.doc.unsaved_changes() && (self.doc.name.is_some() || !self.graph.nodes.is_empty())
    }
}
