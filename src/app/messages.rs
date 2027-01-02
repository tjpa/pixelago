//! The engine's messages, one at a time: the connection's events, pictures, and each kind of server message.

use egui::TextureOptions;
use pixelago_protocol::{ClientMsg, Input, NodeTypeSpec, Problem, ServerMsg};

use super::{App, Bench, Tab, console};
use crate::canvas::NodeStatus;
use crate::conn::Incoming;
use crate::editor::{catalog_map, stress};

/// A picture's small copy for its node (at most 512 pixels a side: the canvas draws it small): its size and RGBA.
fn small_copy(rgba: &image::RgbaImage) -> ([usize; 2], Vec<u8>) {
    let (w, h) = rgba.dimensions();
    let s = (512.0 / w.max(h) as f32).min(1.0);
    let side = |n: u32| ((n as f32 * s) as u32).max(1);
    let small = image::imageops::thumbnail(rgba, side(w), side(h));
    ([small.width() as usize, small.height() as usize], small.into_raw())
}

impl App {
    /// One message from the engine; answers whether the connection ended.
    pub(super) fn handle_one(&mut self, ctx: &egui::Context, now: f64, inc: Incoming) -> bool {
        match inc {
            Incoming::Opened => {
                self.link_opened(now);
            }
            Incoming::Closed => {
                if self.connected {
                    self.link_lost(now);
                } else {
                    self.disconnect();
                    if !self.try_later(now) {
                        self.set_status("The engine closed the connection.", true);
                        self.on_connect_failed(now);
                    }
                }
                return true;
            }
            Incoming::UnreadableHello { protocol, error } => {
                // too old: the same words as a readable hello's; else the mismatch, if any, and why it failed
                let m = match crate::version::on_hello(protocol) {
                    v if !v.connect => v.message.unwrap_or(error),
                    _ => error,
                };
                self.set_status(&m, true);
                self.let_go();
                return true;
            }
            Incoming::Error(e) => {
                if !self.connected {
                    self.disconnect();
                    if !self.try_later(now) {
                        self.set_status(&e, true);
                        self.on_connect_failed(now);
                    }
                    return true;
                }
                self.set_status(&e, true);
            }
            Incoming::ImageData {
                folder,
                name,
                max,
                full,
                png,
            } => {
                if let Some(full) = full {
                    self.gallery.sizes.insert((folder.clone(), name.clone()), full);
                }
                self.on_image_data(ctx, folder, name, max, png)
            }
            Incoming::Preview { node, w, h, rgb, .. } => {
                // (a sampler's preview is RGB: opaque)
                let rgba: Vec<u8> = rgb.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
                self.picture(ctx, node, [w as usize, h as usize], &rgba, None);
            }
            Incoming::Image {
                node,
                input: Some(input),
                png,
                ..
            } => self.on_compared(ctx, node, input == "image_b", png),
            Incoming::Image { node, path, png, .. } => self.on_image(ctx, node, path, png),
            Incoming::Video {
                node,
                name,
                size,
                secs,
                jpeg,
            } => {
                // (its first frame on the node, to play it from, and where it went)
                if let Some(img) = crate::picture::decode(&jpeg) {
                    let (small_size, small) = small_copy(&img.to_rgba8());
                    self.picture(ctx, node, small_size, &small, Some(size));
                    if let Some(p) = self.tab_mut().canvas.pictures.get_mut(&node) {
                        p.video = Some(secs);
                    }
                }
                self.set_status(&format!("Saved {}.", super::files::base_of(&name)), false);
                // (an engine that does not say its name: it is not offered to play)
                if !name.is_empty() {
                    self.tab_mut().node_videos.insert(node, name);
                }
            }
            Incoming::FileData {
                root,
                path,
                size,
                offset,
                bytes,
            } => self.on_file_data(now, root, path, size, offset, bytes),
            Incoming::Msg(m, re) => return self.on_msg(ctx, now, m, re),
        }
        false
    }

    /// A job's image: shown in the Image tab, and small on its node.
    fn on_image(&mut self, ctx: &egui::Context, node: u32, path: String, png: Vec<u8>) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(p) = &self.test.save {
            let _ = std::fs::write(p, &png);
        }
        match crate::picture::decode(&png) {
            Some(img) => {
                let rgb = img.to_rgba8();
                let size = [rgb.width() as usize, rgb.height() as usize];
                let tex = ctx.load_texture(
                    format!("image {node}"),
                    super::texture_image(ctx, size, rgb.as_raw()),
                    TextureOptions::LINEAR,
                );
                let file = path.rsplit(['/', '\\']).next().unwrap_or("image.png").to_string();
                self.agent_image(node, &file);
                let png = std::sync::Arc::new(png);
                self.tab_mut().node_files.insert(node, (path.clone(), png.clone()));
                self.tab_mut().image = Some((tex, size, path));
                self.tab_mut().image_png = Some((file, png));
                // a thumbnail on the node (a small copy: the canvas draws it small)
                let full = Some(rgb.dimensions().into());
                let (size, small) = small_copy(&rgb);
                self.picture(ctx, node, size, &small, full);
                // the sampler's preview has done its job: the image takes its place (from Properties; the Queue,
                // Gallery and JSON tabs are left as they are; not for a tab not shown)
                if self.right_tab == Tab::Node && !self.wfs.lent() {
                    self.right_tab = Tab::Image;
                }
            }
            None => self.set_status("Cannot decode the image.", true),
        }
    }

    /// One of a Compare images node's two images (`b`: the second): small on the node, its file kept for the viewer.
    fn on_compared(&mut self, ctx: &egui::Context, node: u32, b: bool, png: Vec<u8>) {
        let Some(img) = crate::picture::decode(&png) else {
            self.set_status("Cannot decode the image.", true);
            return;
        };
        let rgba = img.to_rgba8();
        let full = Some(rgba.dimensions().into());
        let (size, small) = small_copy(&rgba);
        if b {
            let img = super::texture_image(ctx, size, &small);
            let tex = ctx.load_texture(format!("compared {node}"), img, TextureOptions::LINEAR);
            let tab = self.tab_mut();
            let other = crate::canvas::Picture {
                tex: tex.id(),
                size: egui::vec2(size[0] as f32, size[1] as f32),
                full,
                video: None,
            };
            // (the line stays where it was left)
            let split = tab.canvas.compares.get(&node).map_or(0.5, |c| c.split);
            tab.canvas
                .compares
                .insert(node, crate::canvas::Compared { other, split });
            tab.compared_tex.insert(node, tex);
        } else {
            self.picture(ctx, node, size, &small, full);
        }
        self.tab_mut().compared.entry(node).or_default()[b as usize] = Some(std::sync::Arc::new(png));
    }

    /// A server message, and the number of the message it answers, if any; answers whether the connection ended.
    fn on_msg(&mut self, ctx: &egui::Context, now: f64, m: ServerMsg, re: Option<u64>) -> bool {
        // (a run the assistant waits for: what it made, and its end)
        self.agent_watch(&m, re, now);
        let ends = m.ends_job();
        let job = m.job();
        // how it ended, for a notification
        let outcome = match &m {
            ServerMsg::Done { ms, .. } => Some(Ok(*ms)),
            ServerMsg::Failed { error, .. } => Some(Err(error.clone())),
            _ => None,
        };
        match m {
            ServerMsg::Hello {
                protocol,
                engine,
                catalog,
            } => {
                if self.on_hello(now, protocol, engine, catalog) {
                    return true;
                }
            }
            ServerMsg::Queued { job, ahead } => self.on_queued(job, ahead, re),
            ServerMsg::Started { job } => {
                // (a new run: the last one's failure is old news)
                self.failure = None;
                self.on_started(job, now)
            }
            ServerMsg::Accepted { run, reused, .. } => self.on_accepted(run, reused),
            ServerMsg::Rejected { problems, .. } if self.test.compare => {
                #[cfg(not(target_arch = "wasm32"))]
                println!("engine: {}", serde_json::to_string(&problems).unwrap_or_default());
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ServerMsg::Rejected { errors, problems, .. } => self.on_rejected(now, errors, problems),
            ServerMsg::NodeStart { node, .. } => {
                self.tab_mut().canvas.status.insert(node, NodeStatus::Running);
                self.tab_mut().canvas.notices.remove(&node);
                let title = self
                    .tab()
                    .graph
                    .node(node)
                    .map(|n| n.title(n.spec(&self.cat)).to_string());
                self.set_status(&format!("Running {}…", title.as_deref().unwrap_or("a node")), false);
            }
            ServerMsg::Progress { node, step, of, .. } => self.on_progress(node, step, of),
            ServerMsg::NodeDone { node, ms, .. } => self.on_node_done(node, ms),
            // a rejected job also ends "done": its problems stay in the status
            ServerMsg::Done { .. }
                if !self.tab().canvas.problems.is_empty() || !self.tab().canvas.graph_problems.is_empty() => {}
            ServerMsg::Done { .. } => {
                self.set_status(&format!("Done in {:.2} s.", now - self.tab().started), false);
                self.note(&self.tab().status.clone(), false);
            }
            ServerMsg::Failed { error, node, code, .. } => self.on_failed(error, node, code),
            ServerMsg::Interrupted { .. } => self.set_status("Stopped.", false),
            ServerMsg::Cancelled { .. } => self.set_status("Cancelled.", false),
            ServerMsg::Stopping { .. } => self.set_status("Stopping…", false),
            // (a message from a newer engine this app does not know: nothing it needs)
            ServerMsg::Unknown => {}
            // (a thumbnail asked for of a video that has none inside: its tile keeps its icon)
            ServerMsg::Error { code: Some(c), .. } if c == pixelago_protocol::code::NO_PICTURE => {}
            ServerMsg::Error { message, .. } if self.transfer_refused(re, &message) => {}
            ServerMsg::Error { message, .. } if self.fetch_refused(re, &message) => {}
            ServerMsg::Error { message, .. } => {
                self.on_refused(re);
                self.set_status(&message, true)
            }
            ServerMsg::Files {
                folder,
                names,
                families,
            } => self.on_files(folder, names, families),
            ServerMsg::Uploaded { file, .. } => {
                if !self.on_input_uploaded(&file, re) {
                    self.on_uploaded(file, re)
                }
            }
            ServerMsg::Copied { copies, .. } => self.on_copied(copies, re),
            ServerMsg::Saved { name } => self.on_saved(name, None),
            ServerMsg::Variables { library } => self.on_variables(library),
            ServerMsg::GraphFile { name, graph } => {
                self.remember_recent(&name);
                self.open_tab();
                self.open_value(Some(name), &graph);
                self.opened_now();
            }
            ServerMsg::Queue {
                running,
                waiting,
                paused,
            } => self.on_queue(running, waiting, paused),
            ServerMsg::Ran { run } => self.on_ran(run),
            ServerMsg::History { runs } => self.runs.history = runs,
            ServerMsg::Cache { cache } => self.on_cache(cache),
            ServerMsg::System { system } => self.system = Some(system),
            ServerMsg::Log { lines } => self.console.engine_sent(&lines),
            ServerMsg::Unloaded {
                models,
                host_mb,
                gpu_mb,
            } => self.on_unloaded(models, host_mb, gpu_mb),
            ServerMsg::RunGraph { run, graph } => self.open_run(run.job, &graph),
            // (a conversation's text and answer, protocol 14: this frontend does not chat yet)
            ServerMsg::ChatDelta { .. } | ServerMsg::ChatDone { .. } => {}
            ServerMsg::OutputFile { name, .. } => {
                self.set_status(&format!("Saved {}.", super::files::base_of(&name)), false);
            }
            ServerMsg::Text { node, text, .. } => {
                self.tab_mut().canvas.texts.insert(node, text);
            }
            ServerMsg::Notice { node, text, .. } => {
                // (under the node while the graph is open, and kept in the console)
                self.note(&text, false);
                self.set_status(&text, false);
                self.tab_mut().canvas.notices.insert(node, text);
            }
            ServerMsg::Image { .. }
            | ServerMsg::Video { .. }
            | ServerMsg::Preview { .. }
            | ServerMsg::ImageData { .. }
            | ServerMsg::FileData { .. } => {}
            ServerMsg::Access { write, local, renew } => {
                self.files.renew = renew;
                self.on_access(write, local)
            }
            ServerMsg::Token { token } => {
                self.files.new_token = Some(token);
                self.set_status(
                    "The engine has a new access token; its connections from other machines were ended.",
                    false,
                );
            }
            ServerMsg::Folder { root, entries, free } => self.on_folder(root, entries, free),
            ServerMsg::PutAt {
                root,
                path,
                offset,
                done,
                ..
            } => self.on_put_at(now, re, root, path, offset, done),
            ServerMsg::Moved { root, moves, rewritten } => self.on_moved(root, moves, rewritten, re),
            ServerMsg::ModelUses { uses } => self.on_model_uses(uses),
            ServerMsg::Made { root, path } => self.on_made(root, path, re),
            ServerMsg::Deleted { root, paths, trash } => self.on_deleted(root, paths, trash, now, re),
            ServerMsg::Trash { items, settings } => self.on_trash(items, settings),
            ServerMsg::Fetches { items } => self.on_fetches(items),
        }
        if ends {
            self.on_job_end(ctx, job, outcome, now);
        }
        false
    }

    /// Asks for what the app watches on the engine: the queue and the history, the machine's load, the log, the
    /// cache, the variables, the files and the fetches (each as far as the engine's protocol has it).
    pub(super) fn subscribe(&mut self) {
        self.subscribed = true;
        // the shared queue and the history
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::WatchQueue);
            c.send(&ClientMsg::ListHistory);
        }
        // the engine machine's load, for the monitor bar
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::WatchSystem);
        }
        // the engine's log for the console, unless this app started the engine and reads its log
        // file
        if !self.reads_engine_log()
            && let Some(c) = &mut self.conn
        {
            c.send(&ClientMsg::WatchLog);
            self.console.sent_again = true;
        }
        // how the engine spends memory (this app's settings)
        self.send_memory_settings();
        // the engine's cache, for the marks of what a run would reuse
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::WatchCache);
        }
        // the variables library every frontend of the engine shares (protocol 15)
        if pixelago_protocol::supports(self.protocol, pixelago_protocol::Feature::VariablesLibrary)
            && let Some(c) = &mut self.conn
        {
            c.send(&ClientMsg::WatchVariables);
        }
        // the engine's files, and whether this connection may change them (protocol 16)
        if pixelago_protocol::supports(self.protocol, pixelago_protocol::Feature::Files) {
            self.watch_files();
        }
        // what the engine is fetching (protocol 18)
        if pixelago_protocol::supports(self.protocol, pixelago_protocol::Feature::Fetch) {
            self.watch_fetches();
        }
    }

    /// The engine's hello: its catalog, what to watch, and the graph to open first; answers whether the engine was
    /// let go (too old).
    fn on_hello(&mut self, now: f64, protocol: u32, engine: String, catalog: Vec<NodeTypeSpec>) -> bool {
        // too old an engine is let go; a newer one is used, with what this app knows
        let verdict = crate::version::on_hello(protocol);
        if let Some(m) = &verdict.message {
            self.set_status(m, true);
        }
        if !verdict.connect {
            self.let_go();
            return true;
        }
        self.engine = format!("{engine}, protocol {protocol}");
        self.protocol = protocol;
        // (protocol 19) on another machine, nothing but the token is answered until the engine takes it: it is sent
        // first, and what the app watches is asked for once the engine says this connection may (`on_access`)
        if pixelago_protocol::supports(protocol, pixelago_protocol::Feature::TokenForAll) {
            // (and anything else the app sends meanwhile, a file list a drop-down asks for, waits with it)
            if let Some(c) = &mut self.conn {
                c.hold();
            }
            self.send_access();
        } else {
            self.subscribe();
        }
        self.take_catalog(catalog);
        self.open_first_graph();
        if self.test.autorun {
            self.test.autorun = false;
            self.run(now);
        }
        if self.test.bench {
            self.bench = Some(Bench {
                frames: 0,
                cpu: vec![],
                dt: vec![],
            });
        }
        false
    }

    /// The engine's node types: the ports' names and colours, the generic loaders, the palette in pipeline order, and
    /// the file lists its file inputs need.
    pub(super) fn take_catalog(&mut self, mut catalog: Vec<NodeTypeSpec>) {
        // (a type with an input of a kind this app does not know, from a newer engine: left out, so a graph with it
        // shows it as a type the engine does not offer)
        let newer: Vec<String> = catalog
            .iter()
            .filter(|t| t.inputs.iter().any(|i| i.kind == pixelago_protocol::InputKind::Unknown))
            .map(|t| t.title().to_string())
            .collect();
        if !newer.is_empty() {
            catalog.retain(|t| !t.inputs.iter().any(|i| i.kind == pixelago_protocol::InputKind::Unknown));
            let s = format!(
                "Nodes this app is too old for: {}. Update the app to use them.",
                newer.join(", ")
            );
            self.set_status(&s, false);
        }
        self.shared.port_names = catalog
            .iter()
            .flat_map(|t| t.outputs.iter().map(|o| (o.port, o.name.clone())))
            .collect();
        // the generic loaders (protocol 9): the type each resolves to by family, and their own ports
        self.shared.resolved = catalog
            .iter()
            .filter_map(|t| Some(((t.resolves.clone()?, t.family.clone()?), t.name.clone())))
            .collect();
        self.shared.covers = crate::canvas::covers_of(&catalog);
        self.cat = catalog_map(&catalog);
        self.engine_catalog = catalog.clone();
        // the palette: not the types a loader resolves to (a graph names the loader)
        self.catalog = catalog.into_iter().filter(|t| t.resolves.is_none()).collect();
        // the sections in the order a workflow uses them, any others after them by name; within one, the engine's
        // own order (it lists each category's nodes in the order a workflow uses them: a stable sort keeps it)
        let section = |c: Option<&str>| {
            ["Models", "Conditioning", "Sampling", "Image", "Upscale", "Text"]
                .iter()
                .position(|s| Some(*s) == c)
                .unwrap_or(9)
        };
        self.catalog.sort_by(|a, b| {
            (section(a.category.as_deref()), &a.category).cmp(&(section(b.category.as_deref()), &b.category))
        });
        // the file lists the catalog's file inputs need
        for t in &self.catalog {
            for i in &t.inputs {
                if let Some(f) = &i.ui.folder {
                    self.shared.want_files.insert(f.clone());
                }
            }
        }
    }

    /// Nothing was open last time: the templates to start from, unless a graph is open already (one dropped on the
    /// window while the engine started) or they are turned off in Preferences.
    pub(super) fn offer_templates(&mut self) {
        if !self.holds_a_graph() && self.shell.settings.templates_on_new {
            self.show_templates(true);
        }
    }

    /// What is shown once the engine is there: the workflows open last time (once), else the templates to start from
    /// (unless turned off in Preferences), over an empty tab; a test run's graph.
    fn open_first_graph(&mut self) {
        if !self.test.any() && !self.wfs.restored {
            // (not over a graph opened while the engine started)
            if !self.restore_session() {
                self.offer_templates();
            }
        } else if self.test.any() && self.tab().graph.nodes.is_empty() {
            if self.test.bench {
                self.tab_mut().graph = stress(&self.cat, 200, 7);
                self.tab_mut().canvas.fit_later();
                self.sync_json();
            } else {
                // a graph file, or a PNG Pixelago saved (the graph it carries)
                let open = self.test.open.clone();
                match open.as_deref() {
                    Some(p) if p.ends_with(".png") => {
                        match std::fs::read(p).ok().and_then(|b| crate::picture::graph(&b)) {
                            Some(v) => self.open_value(None, &v),
                            None => {
                                let first = self.first_template();
                                self.load_json(&first)
                            }
                        }
                    }
                    _ => match open.and_then(|p| std::fs::read_to_string(p).ok()) {
                        Some(text) => self.load_json(&text),
                        None => {
                            let first = self.first_template();
                            self.load_json(&first)
                        }
                    },
                }
                if let Some(id) = self.test.select {
                    self.tab_mut().canvas.selected.insert(id);
                    self.right_tab = Tab::Node;
                    self.shell.settings.right_open = true;
                }
            }
        }
    }

    /// A job accepted: the nodes it runs and those it reuses.
    fn on_accepted(&mut self, run: Vec<u32>, reused: Vec<u32>) {
        if self.test.marks == 4 {
            #[cfg(not(target_arch = "wasm32"))]
            println!("engine reused: {reused:?}");
            self.test.marks = 5;
        }
        for id in &run {
            self.tab_mut().canvas.status.insert(*id, NodeStatus::Queued);
        }
        for id in &reused {
            self.tab_mut().canvas.status.insert(*id, NodeStatus::Reused);
            let kind = self
                .tab()
                .graph
                .node(*id)
                .map(|n| n.title(n.spec(&self.cat)).to_string())
                .unwrap_or_default();
            self.tab_mut().times.push((kind, None));
        }
        self.set_status(
            &format!(
                "Running {}, reusing {}.",
                crate::words::count(run.len(), "node", "nodes"),
                reused.len()
            ),
            false,
        );
    }

    /// A job the engine refused: the models it misses, its problems on the nodes, and the card.
    fn on_rejected(&mut self, now: f64, errors: Vec<String>, problems: Vec<Problem>) {
        self.tab_mut().run_mode.failed();
        // model files the engine does not have: the window to fetch them (the run waits on them)
        let rows = self.missing_from(&problems);
        let models = !rows.is_empty();
        if models {
            self.need_models(rows, now);
        }
        // the engine's word (the check's marks, the same problems, give way to it)
        self.tab_mut().canvas.failed = None;
        self.mark_problems(&problems);
        let lines = self.problem_lines(&problems);
        // (missing models have their window; anything else, the card)
        if !models {
            self.failure = Some(self.cannot_run(&problems, &errors));
        }
        let said = super::problems::cannot_run_line(if lines.is_empty() { &errors } else { &lines });
        self.set_status(&said, true)
    }

    /// A node's step (a sampler's, or a part of the work of another), or tokens (Generate text's).
    fn on_progress(&mut self, node: u32, step: u32, of: u32) {
        if self.test.shot_at_step == Some(step) && self.test.screenshot.is_some() {
            self.test.shot_at_step = None;
            self.test.shoot_in = Some(3);
        }
        self.tab_mut().progress = Some((step, of));
        self.tab_mut().canvas.progress.insert(node, (step, of));
        // (Generate text counts the tokens it has written, of at most its max tokens)
        let text = self.tab().graph.node(node).is_some_and(|n| n.kind == "GenerateText");
        if text {
            let slow = if self.tab().canvas.notices.contains_key(&node) {
                "; slowly, see the note under the node"
            } else {
                ""
            };
            self.set_status(
                &format!(
                    "Generating text: {} (at most {of}){slow}",
                    crate::words::count(step as usize, "token", "tokens")
                ),
                false,
            );
        } else {
            // (a sampler makes latents; the others that take steps read, encode or decode)
            let other = (self.tab().graph.node(node)).filter(|n| !n.kind.contains("Sample"));
            let what = match other {
                Some(n) => format!("{}: {step} of {of}", n.title(n.spec(&self.cat))),
                None => format!("Sampling: step {step} of {of}"),
            };
            self.set_status(&what, false);
        }
    }

    /// A node finished, in `ms`.
    fn on_node_done(&mut self, node: u32, ms: u64) {
        self.tab_mut().canvas.status.insert(node, NodeStatus::Done);
        self.tab_mut().canvas.times.insert(node, ms);
        let kind = self
            .tab()
            .graph
            .node(node)
            .map(|n| n.title(n.spec(&self.cat)).to_string())
            .unwrap_or_default();
        self.tab_mut().times.push((kind, Some(ms as f64 / 1000.0)));
    }

    /// A run failed (at `node`, if it names one).
    pub(super) fn on_failed(&mut self, error: String, node: Option<u32>, code: Option<String>) {
        self.tab_mut().run_mode.failed();
        let title = node
            .and_then(|n| self.tab().graph.node(n))
            .map(|n| n.title(n.spec(&self.cat)).to_string());
        let title = title.map_or_else(|| "The run failed".to_string(), |t| format!("{t} failed"));
        // (the title names the node, by its name and not its number)
        let said = node
            .and_then(|n| error.strip_prefix(&format!("node {n}: ")))
            .unwrap_or(&error);
        // (nor its type again: "Decode failed: Decode: missing inputs")
        let kind = node.and_then(|n| self.tab().graph.node(n)).map(|n| {
            let t = n.spec(&self.cat).map(|t| t.title().to_string());
            (t.unwrap_or_default(), n.kind.clone())
        });
        let said = kind
            .as_ref()
            .and_then(|(t, k)| {
                [t, k]
                    .into_iter()
                    .find_map(|p| said.strip_prefix(p.as_str())?.strip_prefix(": "))
            })
            .unwrap_or(said);
        let mut f = console::Failure::of(title.clone(), said, code.as_deref());
        let said = f.reason.clone();
        // (the engine's own words, when the app has plainer ones: the status bar and the marks say those)
        self.note(&format!("{title}: {error}"), true);
        f.error = error;
        f.at = node.map(|n| (self.here(), n));
        f.node = node.and_then(|n| self.tab().graph.node(n)).map(|n| n.kind.clone());
        self.failure = Some(f);
        for s in self.tab_mut().canvas.status.values_mut() {
            if *s == NodeStatus::Running {
                *s = NodeStatus::Failed;
            }
        }
        if let Some(n) = node {
            self.tab_mut().canvas.failed = Some((n, said.clone()));
            self.tab_mut()
                .canvas
                .problems
                .entry(n)
                .or_default()
                .push((None, said.clone()));
        }
        // (not an error to the console, which has it above)
        let t = self.tab_mut();
        (t.status, t.error) = (format!("{title}: {said}"), true);
    }

    /// A folder's file list, and each model's family.
    fn on_files(&mut self, folder: String, names: Vec<String>, families: Vec<Option<Result<String, String>>>) {
        // each model's family as the engine read it (protocol 9; an older engine sends none)
        for (n, f) in names.iter().zip(families) {
            match f {
                Some(f) => self.shared.families.insert(n.clone(), f),
                None => self.shared.families.remove(n),
            };
        }
        self.shared.files.insert(folder, names);
        self.shared.families_stamp += 1;
        // (the families may change what the graph's loaders are: it is checked again)
        self.live_again();
    }

    /// An uploaded image, sound or video: the node that waits for it takes its name.
    fn on_uploaded(&mut self, file: String, re: Option<u64>) {
        if let Some(at) = re.and_then(|r| self.uploads.remove(&r)) {
            self.give_file(at, &file);
        }
        self.want_inputs();
        self.set_status(&format!("Uploaded {file}."), false);
    }

    /// Asks for the lists of the pictures, sounds and videos in the input folder again.
    pub(super) fn want_inputs(&mut self) {
        let lists = ["input", pixelago_protocol::SOUNDS, pixelago_protocol::VIDEOS].map(String::from);
        self.shared.want_files.extend(lists);
        self.ask_files(true);
    }

    /// The file `file` of the input folder set on the node (of the tab) that loads such files.
    pub(super) fn give_file(&mut self, (tab, node): (u64, u32), file: &str) {
        self.lend(tab, |a| {
            let (input, list) = match a.loads((tab, node)) {
                Some("audio") => ("sound", pixelago_protocol::SOUNDS),
                Some("video") => ("video", pixelago_protocol::VIDEOS),
                _ => {
                    a.tab_mut().node_pic.insert(node, file.to_string());
                    ("image", "input")
                }
            };
            // (known to be there before the engine's next list says so)
            if let Some(l) = a.shared.files.get_mut(list)
                && !l.iter().any(|f| f == file)
            {
                l.push(file.to_string());
            }
            if let Some(n) = a.tab_mut().graph.nodes.iter_mut().find(|n| n.id == node) {
                n.lits.insert(input.into(), Input::Text(file.to_string()));
            }
            a.sync_json();
        });
    }

    /// Models unloaded, and the memory freed.
    fn on_unloaded(&mut self, models: u32, host_mb: [u64; 2], gpu_mb: [u64; 2]) {
        let gb = |mb: u64| mb as f64 / 1024.0;
        let text = if models == 0 {
            "No models were loaded.".to_string()
        } else {
            format!(
                "Unloaded {}: freed {:.1} GB of GPU memory and {:.1} GB of RAM.",
                crate::words::count(models as usize, "model", "models"),
                gb(gpu_mb[0].saturating_sub(gpu_mb[1])),
                gb(host_mb[0].saturating_sub(host_mb[1]))
            )
        };
        self.set_status(&text, false);
    }

    /// A job ended: the run's end, a notification while the app is in the background, a test run's screenshot.
    fn on_job_end(&mut self, ctx: &egui::Context, job: Option<u64>, outcome: Option<Result<u64, String>>, now: f64) {
        self.on_ended(job, now);
        self.marks_step(ctx);
        // the last of this tab's jobs, while the app is in the background: a notification
        if let Some(o) = outcome
            && self.shell.settings.notify
            && self.runs.mine.is_empty()
            && self.runs.unnumbered.is_empty()
            && crate::notify::in_background(ctx)
        {
            let name = self.tab().doc.name.clone().unwrap_or_else(|| "untitled".into());
            match o {
                Ok(ms) => {
                    let secs = ms as f64 / 1000.0;
                    crate::notify::send(
                        ctx,
                        &format!("{name} is done"),
                        &if secs < 10.0 {
                            format!("Finished in {secs:.2} s.")
                        } else {
                            format!("Finished in {secs:.1} s.")
                        },
                    )
                }
                Err(e) => crate::notify::send(ctx, &format!("{name} failed"), &e),
            }
        }
        // (a test run: after its last job)
        if (self.test.save.is_some() || self.test.screenshot.is_some())
            && self.runs.mine.is_empty()
            && self.runs.unnumbered.is_empty()
        {
            self.test.shoot_in = Some(3);
        }
    }
}
