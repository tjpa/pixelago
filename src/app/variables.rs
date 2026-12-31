//! The Variables tab: the names a workflow's texts use (`editor::vars`), in their layers: this workflow's variables,
//! the environment chosen and the global ones (both kept by the engine, shared by every workflow: protocol 15), the
//! built-in values, and a sweep over every combination of the lists and sequences used. Variables are added, renamed
//! (the texts of the workflow naming it following) and removed here; the library is saved to the engine once it
//! stands still.

use egui::{RichText, Sense, vec2};
use pixelago_protocol::ClientMsg;

use super::App;
use crate::editor::EGraph;
use crate::editor::vars::{self, Environment, Layer, Library, Now, Outer, Scope, Var, VarKind};
use crate::icons::Icon;
use crate::theme;

/// What the tab asked for, done once it is drawn.
#[derive(Default)]
struct Asks {
    /// the workflow changed
    graph: bool,
    /// the library changed
    lib: bool,
    /// the environment chosen changed
    env: bool,
    sweep: bool,
}

impl App {
    pub(super) fn variables_tab(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        let shared = self.library_shared();
        let axes = self.tab().graph.sweep(&self.shared.outer);
        let builtins = self.shared.builtins.clone();
        let outer = self.shared.outer.clone();
        let batch = self.runs.batch.clamp(1, 99) as usize;
        let connected = self.connected;
        let mut asks = Asks::default();
        let g = &mut self.tabs[self.cur].graph;
        let lib = &mut self.lib;
        let env = &mut self.shell.settings.environment;
        egui::ScrollArea::vertical().id_salt("variables").show(ui, |ui| {
            ui.label(
                RichText::new("Write {{name}} in any text: a run puts the variable's value there.")
                    .color(theme::muted())
                    .size(12.5),
            );
            environment_row(ui, lib, env, shared, &mut asks);
            let uses = uses(g);
            // this workflow's
            theme::section(ui, "This workflow");
            let r = cards(ui, &mut g.vars, Layer::Workflow, &uses, g.choices.seed, &|_| None);
            asks.graph |= r.changed;
            if let Some((old, new)) = r.rename {
                rename_in(g, &old, &new);
            }
            add_row(ui, &mut g.vars, &uses, lib, env, &mut asks);
            // the environment's
            let wf: Vec<String> = g.vars.iter().map(|v| v.name.clone()).collect();
            if let Some(e) = lib.environments.iter_mut().find(|e| &e.name == env) {
                theme::section(ui, &format!("Environment · {}", e.name));
                let by_wf = |n: &str| wf.iter().any(|w| w == n).then_some(Layer::Workflow);
                let r = cards(ui, &mut e.vars, Layer::Environment, &uses, g.choices.seed, &by_wf);
                asks.lib |= r.changed;
                if let Some((old, new)) = r.rename {
                    rename_in(g, &old, &new);
                    asks.graph = true;
                }
                if ui.button("Add variable").clicked() {
                    e.vars.push(new_var(&e.vars));
                    asks.lib = true;
                }
            }
            // the global ones
            theme::section(ui, "Global");
            if !shared {
                ui.label(
                    RichText::new(if connected {
                        "This engine is older and keeps no shared variables: environments and global variables need \
                         an engine of protocol 15."
                    } else {
                        "Connect to an engine to see the global variables and environments it keeps."
                    })
                    .color(theme::faint())
                    .size(12.0),
                );
            } else {
                let envs: Vec<String> = lib
                    .environments
                    .iter()
                    .filter(|e| &e.name == env)
                    .flat_map(|e| e.vars.iter().map(|v| v.name.clone()))
                    .collect();
                let by = |n: &str| {
                    if wf.iter().any(|w| w == n) {
                        Some(Layer::Workflow)
                    } else {
                        envs.iter().any(|w| w == n).then_some(Layer::Environment)
                    }
                };
                let r = cards(ui, &mut lib.global, Layer::Global, &uses, g.choices.seed, &by);
                asks.lib |= r.changed;
                if let Some((old, new)) = r.rename {
                    rename_in(g, &old, &new);
                    asks.graph = true;
                }
                ui.label(
                    RichText::new(
                        "Every workflow can use these; a workflow's or the environment's of the same name win.",
                    )
                    .color(theme::faint())
                    .size(12.0),
                );
                if ui.button("Add variable").clicked() {
                    lib.global.push(new_var(&lib.global));
                    asks.lib = true;
                }
            }
            // the built-ins
            theme::section(ui, "Built-in values");
            let scope = Scope {
                workflow: &g.vars,
                outer: &outer,
                builtins: &builtins,
                seed: g.choices.seed,
            };
            ui.scope(|ui| builtin_rows(ui, &scope));
            // a sweep
            if !axes.is_empty() {
                theme::section(ui, "Sweep");
                let combos: usize = axes.iter().map(|(_, items)| items.len()).product();
                let what = axes
                    .iter()
                    .map(|(k, items)| format!("{k} ({})", items.len()))
                    .collect::<Vec<_>>()
                    .join(" × ");
                ui.label(RichText::new(what).color(theme::muted()).size(12.5));
                let runs = combos * batch;
                let text = if batch == 1 {
                    format!("Run all {combos} combinations")
                } else {
                    format!("Run all {combos} combinations × {batch}")
                };
                let ok = runs <= MAX_SWEEP && connected;
                if ui
                    .add_enabled(ok, egui::Button::new(text))
                    .on_hover_text("One run for each combination of their items, in order (the run count runs each)")
                    .on_disabled_hover_text(if connected {
                        format!("{runs} runs: a sweep queues at most {}", MAX_SWEEP)
                    } else {
                        "Not connected to an engine".into()
                    })
                    .clicked()
                {
                    asks.sweep = true;
                }
            }
            // the seed lists and choices are picked from (the one the texts' choices share)
            if g.vars.iter().any(|v| v.is_picked()) || lib.global.iter().any(|v| v.is_picked()) {
                ui.add_space(6.0);
                let scope = Scope {
                    workflow: &[],
                    outer: &Outer::default(),
                    builtins: &builtins,
                    seed: g.choices.seed,
                };
                asks.graph |= super::properties::choices_rows(ui, u32::MAX, "vars", "", &mut g.choices, &scope, true);
            }
        });
        if asks.graph {
            self.sync_json();
        }
        if asks.lib {
            self.library_changed(now);
        }
        if asks.env {
            self.store_settings();
            self.live_again();
        }
        if asks.sweep {
            self.run_sweep(now);
        }
    }
}

/// The environment chosen, with buttons for a new one, renaming it and removing it.
fn environment_row(ui: &mut egui::Ui, lib: &mut Library, env: &mut String, shared: bool, asks: &mut Asks) {
    if !shared {
        return;
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Environment").color(theme::faint()).size(12.0));
        let shown = if env.is_empty() { "None" } else { env.as_str() }.to_string();
        egui::ComboBox::from_id_salt("environment")
            .selected_text(shown)
            .width(150.0)
            .show_ui(ui, |ui| {
                if ui.add(crate::theme::selectable(env.is_empty(), "None")).clicked() && !env.is_empty() {
                    env.clear();
                    asks.env = true;
                }
                for e in &lib.environments {
                    if ui.add(crate::theme::selectable(*env == e.name, &e.name)).clicked() && *env != e.name {
                        *env = e.name.clone();
                        asks.env = true;
                    }
                }
            })
            .response
            .on_hover_text("A named set of variables, for every workflow (the run bar switches it too)");
        if ui.button("New").on_hover_text("A new environment, chosen").clicked() {
            let name = (1..)
                .map(|k| format!("Environment {k}"))
                .find(|n| !lib.environments.iter().any(|e| &e.name == n))
                .unwrap();
            lib.environments.push(Environment {
                name: name.clone(),
                vars: vec![],
            });
            *env = name;
            asks.lib = true;
            asks.env = true;
        }
    });
    // the chosen one's name (renamed once the field is left) and its removal (asked once more)
    let Some(i) = lib.environments.iter().position(|e| &e.name == env) else {
        return;
    };
    let id = ui.id().with("environment name");
    let mut buf = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| env.clone());
    let sure = ui.id().with("remove environment");
    ui.horizontal(|ui| {
        ui.label(RichText::new("Name").color(theme::faint()).size(12.0));
        let r = ui.add(
            egui::TextEdit::singleline(&mut buf)
                .margin(crate::theme::FIELD_MARGIN)
                .desired_width(150.0),
        );
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(id, buf.clone()));
        }
        let name = buf.trim().to_string();
        let taken = lib
            .environments
            .iter()
            .enumerate()
            .any(|(k, e)| k != i && e.name == name);
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(id));
            if !name.is_empty() && !taken && name != *env {
                lib.environments[i].name = name.clone();
                *env = name;
                asks.lib = true;
                asks.env = true;
            }
        }
        if trash(ui, "Remove this environment").clicked() {
            ui.data_mut(|d| d.insert_temp(sure, true));
        }
    });
    if ui.data(|d| d.get_temp::<bool>(sure)).unwrap_or(false) {
        let n = lib.environments[i].vars.len();
        // (wrapped: a line wider than the sidebar would widen all that is under it)
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "Remove {} and its {}? Workflows using them lose their values.",
                    lib.environments[i].name,
                    crate::words::count(n, "variable", "variables")
                ))
                .color(theme::err_text())
                .size(12.0),
            )
            .wrap(),
        );
        ui.horizontal(|ui| {
            if ui.add(theme::danger("Remove")).clicked() {
                lib.environments.remove(i);
                env.clear();
                asks.lib = true;
                asks.env = true;
                ui.data_mut(|d| d.remove::<bool>(sure));
            }
            if ui.button("Cancel").clicked() {
                ui.data_mut(|d| d.remove::<bool>(sure));
            }
        });
    }
}

/// Add variable (to this workflow), and for each name the texts use that no layer has, a button adding it: to the
/// workflow, or (when the library is shared) to the global ones.
fn add_row(ui: &mut egui::Ui, vars: &mut Vec<Var>, uses: &Uses, lib: &Library, env: &str, asks: &mut Asks) {
    let envs: Vec<&str> = lib
        .environments
        .iter()
        .filter(|e| e.name == env)
        .flat_map(|e| e.vars.iter().map(|v| v.name.as_str()))
        .collect();
    let missing: Vec<String> = uses
        .counts
        .iter()
        .map(|(n, _)| n)
        .filter(|n| {
            !n.starts_with('$')
                && !vars.iter().any(|v| &v.name == *n)
                && !envs.contains(&n.as_str())
                && !lib.global.iter().any(|v| &v.name == *n)
        })
        .cloned()
        .collect();
    ui.horizontal_wrapped(|ui| {
        if ui.button("Add variable").clicked() {
            vars.push(new_var(vars));
            asks.graph = true;
        }
        for name in missing {
            if ui
                .button(format!("Add {{{{{name}}}}}"))
                .on_hover_text("A text names it, but no layer has it: add it to this workflow")
                .clicked()
            {
                vars.push(Var {
                    name,
                    kind: VarKind::Text,
                    value: String::new(),
                    at: 0,
                });
                asks.graph = true;
            }
        }
    });
}

/// A new variable, named `var1`, `var2`… (the first free among `vars`).
fn new_var(vars: &[Var]) -> Var {
    Var {
        name: (1..)
            .map(|k| format!("var{k}"))
            .find(|n| !vars.iter().any(|v| &v.name == n))
            .unwrap(),
        kind: VarKind::Text,
        value: String::new(),
        at: 0,
    }
}

/// Each `{{old}}` in the workflow's texts made `{{new}}`.
fn rename_in(g: &mut EGraph, old: &str, new: &str) {
    for n in &mut g.nodes {
        for v in n.lits.values_mut() {
            if let pixelago_protocol::Input::Text(t) = v
                && let Some(r) = vars::rename_refs(t, old, new)
            {
                *t = r;
            }
        }
    }
}

/// The built-ins: each name in the mono font, what the next run puts in (cut short to the sidebar's width), and (on
/// hover) what it is.
fn builtin_rows(ui: &mut egui::Ui, scope: &Scope) {
    // (rows one under the other with no gap, each the height of its text)
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.spacing_mut().interact_size.y = 18.0;
    for (name, what) in vars::BUILTINS {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                vec2(96.0, 18.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(96.0);
                    ui.label(RichText::new(format!("{{{{{name}}}}}")).font(theme::mono(12.0)))
                        .on_hover_text(what);
                },
            );
            let v = scope.value(name).unwrap_or_default();
            let shown = if v.is_empty() { "(none)".to_string() } else { v.clone() };
            ui.add(egui::Label::new(RichText::new(shown).color(theme::muted()).size(12.0)).truncate())
                .on_hover_text(if v.is_empty() {
                    what.to_string()
                } else {
                    format!("{v}\n\n{what}")
                });
        });
    }
}

/// What `cards` changed: anything, and a variable renamed (old, new).
#[derive(Default)]
struct CardsOut {
    changed: bool,
    rename: Option<(String, String)>,
}

/// A layer's variables as cards: each a name, a kind and a value, with where it is used and what the next run puts
/// in. `over`: the narrower layer that has a name too (whose value wins).
fn cards(
    ui: &mut egui::Ui,
    vs: &mut Vec<Var>,
    layer: Layer,
    uses: &Uses,
    seed: u64,
    over: &dyn Fn(&str) -> Option<Layer>,
) -> CardsOut {
    let mut out = CardsOut::default();
    let mut remove = None;
    let names: Vec<String> = vs.iter().map(|v| v.name.clone()).collect();
    if vs.is_empty() {
        ui.label(RichText::new("None yet.").color(theme::faint()).size(12.0));
    }
    for (i, v) in vs.iter_mut().enumerate() {
        ui.add_space(6.0);
        egui::Frame::NONE
            .fill(theme::raised())
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                // (the name, the value and the lines under it close together)
                ui.spacing_mut().item_spacing.y = 4.0;
                let taken = |name: &str| names.iter().enumerate().any(|(k, n)| k != i && n == name);
                // the name: renamed once the field is left, the texts naming it following
                let id = ui.id().with(("var name", layer.label(), i));
                let mut buf = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| v.name.clone());
                let mut problem = None;
                // (right to left: the bin and the kind first, the name taking what is left, so the card is never
                // wider than the sidebar)
                let row = vec2(ui.available_width(), 30.0);
                ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if trash(ui, "Remove the variable").clicked() {
                        remove = Some(i);
                    }
                    egui::ComboBox::from_id_salt(("var kind", layer.label(), i))
                        .selected_text(v.kind.label())
                        .width(100.0)
                        .show_ui(ui, |ui| {
                            for k in VarKind::ALL {
                                if ui
                                    .add(crate::theme::selectable(v.kind == k, k.label()))
                                    .on_hover_text(k.hint())
                                    .clicked()
                                    && v.kind != k
                                {
                                    v.kind = k;
                                    v.at = 0;
                                    out.changed = true;
                                }
                            }
                        });
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut buf)
                            .font(theme::mono(13.0))
                            .hint_text("name")
                            .margin(crate::theme::FIELD_MARGIN)
                            .desired_width(ui.available_width()),
                    );
                    let name = buf.trim();
                    if !vars::valid_name(name) {
                        problem = Some("A name is letters, digits, _, - and . only.");
                    } else if taken(name) {
                        problem = Some("Another variable here has this name.");
                    }
                    if r.changed() {
                        ui.data_mut(|d| d.insert_temp(id, buf.clone()));
                    }
                    if r.lost_focus() {
                        ui.data_mut(|d| d.remove::<String>(id));
                        if problem.is_none() && name != v.name {
                            if over(&v.name).is_none() {
                                out.rename = Some((v.name.clone(), name.to_string()));
                            }
                            v.name = name.to_string();
                            out.changed = true;
                        }
                    }
                });
                if let Some(p) = problem.filter(|_| buf.trim() != v.name || !vars::valid_name(&v.name)) {
                    ui.label(RichText::new(p).color(theme::err_text()).size(12.0));
                }
                let rows = if v.kind == VarKind::Text { 1 } else { 4 };
                out.changed |= ui
                    .add(
                        egui::TextEdit::multiline(&mut v.value)
                            .hint_text(match v.kind {
                                VarKind::Text => "its value",
                                _ => "one item a line",
                            })
                            .margin(crate::theme::FIELD_MARGIN)
                            .desired_width(f32::INFINITY)
                            .desired_rows(rows),
                    )
                    .changed();
                // what it is used in, and what the next run puts in
                let n = uses.count(&v.name);
                let items = v.items().len();
                let mut about = match (over(&v.name), n) {
                    (Some(l), _) => format!("{}'s of this name wins here", l.label()),
                    (None, 0) => "not used in this workflow".to_string(),
                    (None, n) => format!("used in {}", crate::words::count(n, "text", "texts")),
                };
                match v.kind {
                    VarKind::Text => {}
                    VarKind::List => about.push_str(&format!(
                        " · {}, one picked each run",
                        crate::words::count(items, "item", "items")
                    )),
                    VarKind::Sequence if items > 0 => {
                        about.push_str(&format!(" · next run: item {} of {items}", v.at % items + 1))
                    }
                    VarKind::Sequence => about.push_str(" · no items yet"),
                }
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Label::new(RichText::new(about).color(theme::faint()).size(12.0)).wrap());
                    if v.kind == VarKind::Sequence
                        && v.at % items.max(1) != 0
                        && ui
                            .small_button("Restart")
                            .on_hover_text("Back to the first item")
                            .clicked()
                    {
                        v.at = 0;
                        out.changed = true;
                    }
                });
                if v.kind != VarKind::Text || v.is_picked() {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new("next run").color(theme::faint()).size(12.0));
                        ui.add(
                            egui::Label::new(RichText::new(v.value_for_run(seed)).color(theme::muted()).size(12.5))
                                .selectable(true)
                                .wrap(),
                        );
                    });
                }
            });
    }
    if let Some(i) = remove {
        vs.remove(i);
        out.changed = true;
    }
    out
}

/// Where the variables are used: each name the workflow's texts use, with how many texts.
struct Uses {
    counts: Vec<(String, usize)>,
}

impl Uses {
    fn count(&self, name: &str) -> usize {
        self.counts.iter().find(|(n, _)| n == name).map_or(0, |(_, k)| *k)
    }
}

fn uses(g: &EGraph) -> Uses {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for n in &g.nodes {
        for v in n.lits.values() {
            let pixelago_protocol::Input::Text(t) = v else { continue };
            for name in vars::names_in(t) {
                match counts.iter_mut().find(|(n, _)| *n == name) {
                    Some((_, k)) => *k += 1,
                    None => counts.push((name, 1)),
                }
            }
        }
    }
    Uses { counts }
}

/// A small bin button.
fn trash(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
    let resp = resp.on_hover_text(tip);
    if resp.hovered() {
        ui.painter().rect_filled(r, 5.0, theme::raised_hi());
    }
    let c = if resp.hovered() { theme::text() } else { theme::muted() };
    crate::icons::paint(ui.painter(), r.center(), Icon::Trash, c, 14.0);
    resp
}

/// Seconds the library must stay unchanged before it is saved to the engine (so typing is one save).
const LIB_SETTLE: f64 = 0.6;

impl App {
    /// The layers a run sent now looks names up in: the environment chosen and the global variables, and the time.
    pub(super) fn outer_now(&self) -> Outer {
        Outer::of(&self.lib, &self.shell.settings.environment, local_now())
    }

    /// Once a frame: what previews look names up in, and the library saved once it has stood still.
    pub(super) fn vars_frame(&mut self, ctx: &egui::Context, now: f64) {
        self.shared.outer = self.outer_now();
        let g = &self.tabs[self.cur].graph;
        self.shared.builtins = g.builtins(&self.cat, g.runs + 1);
        let Some(t) = self.lib_dirty else { return };
        if !self.library_shared() {
            return;
        }
        if now - t < LIB_SETTLE || ctx.input(|i| i.pointer.any_down()) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(LIB_SETTLE));
            return;
        }
        let library = serde_json::to_value(&self.lib).unwrap_or_default();
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::SaveVariables { library });
            self.lib_dirty = None;
        }
    }

    /// Whether the engine keeps a library for its frontends (protocol 15).
    pub(super) fn library_shared(&self) -> bool {
        self.connected && pixelago_protocol::supports(self.protocol, pixelago_protocol::Feature::VariablesLibrary)
    }

    /// The engine's library, as kept: taken unless this window has changes it has not saved yet (they are saved
    /// over it).
    pub(super) fn on_variables(&mut self, library: serde_json::Value) {
        if self.lib_dirty.is_some() {
            return;
        }
        let lib: Library = serde_json::from_value(library).unwrap_or_default();
        if lib != self.lib {
            self.lib = lib;
            self.live_again();
        }
    }

    /// The library changed here: saved once it stands still, and the graph checked again.
    pub(super) fn library_changed(&mut self, now: f64) {
        self.lib_dirty = Some(now);
        self.live_again();
    }

    /// The environment's and the global sequences a run took an item from, moved on to their next.
    pub(super) fn advance_library(&mut self, seqs: &[(Layer, String)], now: f64) {
        if seqs.is_empty() {
            return;
        }
        let env = self.shell.settings.environment.clone();
        for (layer, name) in seqs {
            let vs = match layer {
                Layer::Environment => match self.lib.environments.iter_mut().find(|e| e.name == env) {
                    Some(e) => &mut e.vars,
                    None => continue,
                },
                _ => &mut self.lib.global,
            };
            if let Some(v) = vs.iter_mut().find(|v| &v.name == name) {
                v.at = (v.at + 1) % v.items().len().max(1);
            }
        }
        self.library_changed(now);
    }

    /// Queues a run for each combination of the items of the lists and sequences the graph uses (each as many times
    /// as the run count says).
    pub(super) fn run_sweep(&mut self, now: f64) {
        let missing = self.missing_models();
        if !missing.is_empty() {
            self.need_models(missing, now);
            return;
        }
        let axes = self.tab().graph.sweep(&self.outer_now());
        let combos = combinations(&axes);
        let n = self.runs.batch.clamp(1, 99) as usize;
        if combos.len() * n > MAX_SWEEP {
            self.set_status(
                &format!(
                    "{} runs is more than a sweep queues at once ({MAX_SWEEP}): fewer items, or a smaller run count.",
                    combos.len() * n
                ),
                true,
            );
            return;
        }
        for combo in &combos {
            for _ in 0..n {
                let mut outer = self.outer_now();
                outer.fixed = combo.iter().cloned().collect();
                let label = combo
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                if self.submit_run_with(now, &outer, Some(label)).is_none() {
                    return;
                }
            }
        }
        self.tab_mut().started = now;
        self.set_status(
            &format!("Queued {} runs, one for each combination.", combos.len() * n),
            false,
        );
    }
}

/// The most runs a sweep queues.
pub(super) const MAX_SWEEP: usize = 500;

/// Every combination of one item from each axis (name, items): the first axis changing slowest.
pub(super) fn combinations(axes: &[(String, Vec<String>)]) -> Vec<Vec<(String, String)>> {
    let mut out: Vec<Vec<(String, String)>> = vec![vec![]];
    for (name, items) in axes {
        out = out
            .into_iter()
            .flat_map(|c| {
                items.iter().map(move |i| {
                    let mut c = c.clone();
                    c.push((name.clone(), i.clone()));
                    c
                })
            })
            .collect();
    }
    if axes.is_empty() { vec![] } else { out }
}

/// The date and time now, where the person is (natively on Windows, in UTC).
fn local_now() -> Now {
    let (y, mo, d, h, mi, s) = local_parts();
    Now {
        date: format!("{y:04}-{mo:02}-{d:02}"),
        time: format!("{h:02}-{mi:02}-{s:02}"),
    }
}

#[cfg(target_arch = "wasm32")]
fn local_parts() -> (i64, u32, u32, u32, u32, u32) {
    let d = js_sys::Date::new_0();
    (
        d.get_full_year() as i64,
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes(),
        d.get_seconds(),
    )
}

#[cfg(all(unix, not(target_arch = "wasm32")))]
fn local_parts() -> (i64, u32, u32, u32, u32, u32) {
    // SAFETY: `time` with a null pointer only returns the time; `localtime_r` writes only into `tm`, which outlives it
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return utc_parts();
        }
        (
            tm.tm_year as i64 + 1900,
            tm.tm_mon as u32 + 1,
            tm.tm_mday as u32,
            tm.tm_hour as u32,
            tm.tm_min as u32,
            tm.tm_sec as u32,
        )
    }
}

#[cfg(all(not(unix), not(target_arch = "wasm32")))]
fn local_parts() -> (i64, u32, u32, u32, u32, u32) {
    utc_parts()
}

/// The date and time now in UTC (days counted to a civil date).
#[cfg(not(target_arch = "wasm32"))]
fn utc_parts() -> (i64, u32, u32, u32, u32, u32) {
    let secs = super::queue::unix_ms() as i64 / 1000;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // (Howard Hinnant's days-to-civil)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y,
        m,
        d,
        (rem / 3600) as u32,
        (rem % 3600 / 60) as u32,
        (rem % 60) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sweep_runs_every_combination() {
        let axes = vec![
            ("a".to_string(), vec!["1".to_string(), "2".to_string()]),
            ("b".to_string(), vec!["x".to_string(), "y".to_string(), "z".to_string()]),
        ];
        let c = combinations(&axes);
        assert_eq!(c.len(), 6);
        assert_eq!(c[0], [("a".into(), "1".into()), ("b".into(), "x".into())]);
        assert_eq!(c[5], [("a".into(), "2".into()), ("b".into(), "z".into())]);
        assert!(combinations(&[]).is_empty());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_date_reads_as_a_date() {
        let (y, m, d, h, mi, s) = utc_parts();
        assert!(y >= 2025 && (1..=12).contains(&m) && (1..=31).contains(&d));
        assert!(h < 24 && mi < 60 && s < 60);
        let n = local_now();
        assert_eq!((n.date.len(), n.time.len()), (10, 8));
    }
}
