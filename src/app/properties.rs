//! The Properties tab: the selected node's title, type and help, its switches, its problems, and its inputs (where
//! each wire comes from, each value edited at full size, a seed with its mode and ↺), with its picture under them.

use std::collections::HashMap;

use egui::{RichText, vec2};
use pixelago_protocol::{InputKind, InputSpec, NodeTypeSpec};

use super::App;
use crate::canvas::{Canvas, NodeStatus};
use crate::editor::vars;
use crate::editor::{Choices, ENode, EWire, choices};
use crate::theme;
use crate::widgets::value_widget;

/// What the inputs' rows read besides the node: the wires, its problems, the other nodes' titles, the engine's lists.
struct Props<'a> {
    id: u32,
    t: &'a NodeTypeSpec,
    wires: &'a [EWire],
    problems: Option<&'a Vec<(Option<String>, String)>>,
    titles: &'a HashMap<u32, String>,
    files: &'a HashMap<String, Vec<String>>,
    families: &'a HashMap<String, Result<String, String>>,
    port_names: &'a HashMap<u32, String>,
    /// Each seed as the last run of its node sent it, by (node, input): for ↺.
    ran_seeds: &'a HashMap<(u32, String), i64>,
    /// a multiline value whose ⤢ was clicked (its input's name): opened in the large editor
    expand: std::cell::RefCell<Option<String>>,
    /// the node a wire comes from, clicked in the list of inputs: to go to
    go: std::cell::Cell<Option<u32>>,
}

impl App {
    /// The selected node's inputs, edited at full size; answers whether a value changed.
    pub(super) fn properties(&mut self, ui: &mut egui::Ui) -> bool {
        let sel: Vec<u32> = self.tab().canvas.selected.iter().copied().collect();
        let [id] = sel[..] else {
            ui.label(
                RichText::new(if sel.is_empty() {
                    "Select a node to edit it here."
                } else {
                    "Several nodes are selected."
                })
                .color(theme::faint()),
            );
            return false;
        };
        // the other nodes' titles, for where each wire comes from
        let titles: HashMap<u32, String> = self
            .tab()
            .graph
            .nodes
            .iter()
            .map(|m| (m.id, m.title(m.spec(&self.cat)).to_string()))
            .collect();
        let tab = &mut self.tabs[self.cur];
        let picks = &mut tab.graph.choices;
        let scope = vars::Scope {
            workflow: &tab.graph.vars,
            outer: &self.shared.outer,
            builtins: &self.shared.builtins,
            seed: picks.seed,
        };
        let Some(n) = tab.graph.nodes.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        let Some(t) = n.spec(&self.cat) else {
            ui.colored_label(
                theme::err_text(),
                format!("{}: this engine has no such node type.", n.kind),
            );
            return false;
        };
        let mut changed = false;
        node_header(ui, n, t);
        changed |= mode_switches(ui, n);
        if let Some(ps) = tab.canvas.problems.get(&id) {
            ui.add_space(4.0);
            for (_, m) in ps {
                ui.label(RichText::new(m).color(theme::err_text()).size(12.5));
            }
        }
        let p = Props {
            id,
            t,
            wires: &tab.graph.wires,
            problems: tab.canvas.problems.get(&id),
            titles: &titles,
            files: &self.shared.files,
            families: &self.shared.families,
            port_names: &self.shared.port_names,
            ran_seeds: &tab.canvas.ran_seeds,
            expand: Default::default(),
            go: Default::default(),
        };
        let want_files = &mut self.shared.want_files;
        let mut want = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            p.wired_inputs(ui);
            changed |= p.value_inputs(ui, n, picks, &scope, &mut want);
            if t.inputs.iter().any(|i| i.ui.folder.is_some()) && ui.small_button("Refresh file lists").clicked() {
                for i in &t.inputs {
                    if let Some(f) = &i.ui.folder {
                        want_files.insert(f.clone());
                    }
                }
                want = Some(String::new());
            }
            if t.inputs.iter().any(|i| i.ui.image) {
                ui.label(
                    RichText::new("Drop an image on this node to upload it.")
                        .color(theme::faint())
                        .size(12.0),
                );
            }
            for i in &t.inputs {
                let text = match crate::editor::takes_file(i) {
                    Some("audio") => "Drop a sound on this node to upload it, or a video for its sound.",
                    Some("video") => "Drop a video on this node to upload it.",
                    _ => continue,
                };
                ui.label(RichText::new(text).color(theme::faint()).size(12.0));
            }
            node_picture(ui, &tab.canvas, id);
        });
        if let Some(input) = p.expand.take() {
            self.shared.expand = Some((id, input));
        }
        if let Some(from) = p.go.take() {
            tab.canvas.show_node(&tab.graph, &self.cat, from);
        }
        if let Some(f) = want {
            if f.is_empty() {
                self.ask_files(true);
            } else {
                self.shared.want_files.insert(f);
            }
        }
        changed
    }
}

/// Its title, its type as the graph names it with its category and family, and its help.
fn node_header(ui: &mut egui::Ui, n: &ENode, t: &NodeTypeSpec) {
    ui.label(
        RichText::new(n.title(Some(t)))
            .font(theme::semibold(15.0))
            .color(theme::text()),
    );
    let given = n
        .title
        .as_ref()
        .map(|_| format!("{} · ", t.title()))
        .unwrap_or_default();
    // its type as the graph names it (a generic node's, not the type its family resolves it to), and its family
    let family = t
        .family
        .as_deref()
        .filter(|f| t.category.as_deref() != Some(*f))
        .map(|f| format!(" · {f}"))
        .unwrap_or_default();
    ui.label(
        RichText::new(format!(
            "{given}{}{}{family}",
            t.resolves.as_deref().unwrap_or(&t.name),
            t.category.as_deref().map(|c| format!(" · {c}")).unwrap_or_default()
        ))
        .color(theme::faint())
        .size(11.5),
    );
    if let Some(h) = &t.help {
        ui.add_space(4.0);
        ui.label(RichText::new(h).color(theme::text_body()).size(12.5));
    }
}

/// Switching it off, folding it up; answers whether one was clicked.
fn mode_switches(ui: &mut egui::Ui, n: &mut ENode) -> bool {
    let mut changed = false;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        use crate::editor::Mode;
        let key = |a| {
            let k = crate::keys::label(a);
            if k.is_empty() { String::new() } else { format!(" ({k})") }
        };
        for (m, label, tip) in [
            (
                Mode::Bypass,
                "Bypass",
                format!(
                    "Pass its inputs through to the outputs of the same type{}",
                    key(crate::keys::Action::Bypass)
                ),
            ),
            (
                Mode::Mute,
                "Mute",
                format!(
                    "Leave it out of runs, with the nodes that need it{}",
                    key(crate::keys::Action::Mute)
                ),
            ),
        ] {
            if ui
                .add(crate::theme::selectable(n.mode == m, label))
                .on_hover_text(tip)
                .clicked()
            {
                n.mode = if n.mode == m { Mode::Active } else { m };
                changed = true;
            }
        }
        if ui
            .add(crate::theme::selectable(n.collapsed, "Collapse"))
            .on_hover_text(format!("Show only its header{}", key(crate::keys::Action::Collapse)))
            .clicked()
        {
            n.collapsed = !n.collapsed;
            changed = true;
        }
    });
    changed
}

/// An image's size, under it.
fn size_line(ui: &mut egui::Ui, p: &crate::canvas::Picture) {
    if let Some(said) = p.said() {
        let text = egui::RichText::new(said);
        ui.label(text.font(theme::mono(11.0)).color(theme::muted()));
    }
}

/// The picture on the node (a running sampler's preview, with its step), under its inputs.
fn node_picture(ui: &mut egui::Ui, canvas: &Canvas, id: u32) {
    if let Some(p) = canvas.pictures.get(&id) {
        let title = match canvas.progress.get(&id) {
            Some((a, b)) if canvas.status.get(&id) == Some(&NodeStatus::Running) => {
                format!("Preview · step {a} of {b}")
            }
            _ if canvas.compares.contains_key(&id) => "Image A".to_string(),
            _ if p.video.is_some() => "Video".to_string(),
            _ => "Image".to_string(),
        };
        theme::section(ui, &title);
        let w = ui.available_width();
        let s = (w / p.size.x).min(1.0);
        ui.add(egui::Image::new((p.tex, p.size * s)).corner_radius(6));
        size_line(ui, p);
        if let Some(c) = canvas.compares.get(&id) {
            theme::section(ui, "Image B");
            let s = (w / c.other.size.x).min(1.0);
            ui.add(egui::Image::new((c.other.tex, c.other.size * s)).corner_radius(6));
            size_line(ui, &c.other);
        }
    }
}

impl Props<'_> {
    /// Whether an input has a problem.
    fn bad(&self, inp: &InputSpec) -> bool {
        self.problems
            .is_some_and(|ps| ps.iter().any(|(i, _)| i.as_deref() == Some(inp.name.as_str())))
    }

    /// An input's name in a fixed label column, left-aligned (red with a problem), its help on hover.
    fn label(&self, ui: &mut egui::Ui, inp: &InputSpec) {
        let c = if self.bad(inp) {
            theme::err_text()
        } else {
            theme::text_body()
        };
        // a fixed label column, left-aligned
        let l = ui
            .allocate_ui_with_layout(
                vec2(118.0, 26.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(118.0);
                    ui.add(egui::Label::new(RichText::new(inp.label()).color(c).size(12.5)).truncate())
                },
            )
            .inner;
        if let Some(h) = &inp.ui.help {
            l.on_hover_text(h);
        }
    }

    /// A text box's label, then ⤢ and copy after it (as on the node).
    fn text_label(&self, ui: &mut egui::Ui, n: &ENode, inp: &InputSpec) {
        let c = if self.bad(inp) {
            theme::err_text()
        } else {
            theme::text_body()
        };
        let side = crate::widgets::seed_side(26.0);
        let first = ui
            .horizontal(|ui| {
                let l = ui.add(egui::Label::new(RichText::new(inp.label()).color(c).size(12.5)).selectable(false));
                if let Some(h) = &inp.ui.help {
                    l.on_hover_text(h);
                }
                let (r, _) = ui.allocate_exact_size(vec2(2.0 * side + 2.0, side), egui::Sense::hover());
                egui::Rect::from_min_size(r.min, vec2(side, side))
            })
            .inner;
        let text = match n.lits.get(&inp.name) {
            Some(pixelago_protocol::Input::Text(t)) => t.as_str(),
            _ => "",
        };
        let p = ui.painter().clone();
        let key = egui::Id::new(("prop text", self.id, &inp.name));
        if crate::widgets::text_buttons(ui, key, first, text, 1.0, &p) {
            *self.expand.borrow_mut() = Some(inp.name.clone());
        }
    }

    /// A one-line value's label (`label`); changed from its default, a dot after it, and a double-click on it puts
    /// the default back (as on the node). Whether it did.
    fn value_label(&self, ui: &mut egui::Ui, n: &mut ENode, inp: &InputSpec) -> bool {
        let Some(default) = crate::widgets::changed_default(inp, n.lits.get(&inp.name)) else {
            self.label(ui, inp);
            return false;
        };
        let bad = self
            .problems
            .is_some_and(|ps| ps.iter().any(|(i, _)| i.as_deref() == Some(inp.name.as_str())));
        let c = if bad { theme::err_text() } else { theme::text_body() };
        let l = ui
            .allocate_ui_with_layout(
                vec2(118.0, 26.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(118.0);
                    // (the dot's room kept: a long label is cut short before it)
                    ui.scope(|ui| {
                        ui.set_max_width(110.0);
                        ui.add(
                            egui::Label::new(RichText::new(inp.label()).color(c).size(12.5))
                                .truncate()
                                .selectable(false)
                                .sense(egui::Sense::click()),
                        )
                    })
                    .inner
                },
            )
            .inner;
        ui.painter().circle_filled(
            egui::pos2(l.rect.right() + 5.0, l.rect.center().y),
            2.0,
            theme::accent(),
        );
        let shown = crate::widgets::value_text(inp, &default, 28);
        let tip = format!("Changed (default {shown}): double-click to reset");
        // (read off the input, as on the node: the panel's scrolling can take the label's own click)
        let twice = l.contains_pointer() && ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
        match &inp.ui.help {
            Some(h) => l.on_hover_text(format!("{h}\n\n{tip}")),
            None => l.on_hover_text(tip),
        };
        if twice {
            n.lits.insert(inp.name.clone(), default);
        }
        twice
    }

    /// The inputs a wire feeds: where each one's wire comes from, or that it has none.
    fn wired_inputs(&self, ui: &mut egui::Ui) {
        let wired: Vec<&InputSpec> = self
            .t
            .inputs
            .iter()
            .enumerate()
            // (a field's wired twin, not wired, is the field's: listed with the values)
            .filter(|(j, i)| {
                matches!(i.kind, InputKind::Wire { .. }) && crate::editor::values::twin_of(self.t, *j).is_none()
            })
            .map(|(_, i)| i)
            .collect();
        if wired.is_empty() {
            return;
        }
        theme::section(ui, "Inputs");
        for inp in wired {
            let InputKind::Wire { required, port } = inp.kind else {
                continue;
            };
            ui.horizontal(|ui| {
                self.label(ui, inp);
                match self.wires.iter().find(|w| w.to.0 == self.id && w.to.1 == inp.name) {
                    Some(w) => {
                        theme::dot(
                            ui,
                            self.port_names
                                .get(&port)
                                .map_or(theme::muted(), |n| theme::carrier_color(n)),
                            3.5,
                        );
                        let src = self.titles.get(&w.from.0).cloned().unwrap_or_default();
                        // (cut short on a narrow sidebar, rather than widening it)
                        let r = ui.add(
                            egui::Label::new(RichText::new(src).color(theme::muted()).size(12.5))
                                .truncate()
                                .selectable(false)
                                .sense(egui::Sense::click()),
                        );
                        if r.hovered() {
                            ui.painter().hline(
                                r.rect.x_range(),
                                r.rect.bottom() - 1.0,
                                egui::Stroke::new(1.0, theme::muted()),
                            );
                        }
                        // (two nodes may share a name: this tells which)
                        if r.on_hover_text("Go to this node").clicked() {
                            self.go.set(Some(w.from.0));
                        }
                    }
                    None if required => {
                        ui.label(RichText::new("not connected").color(theme::err_text()).size(12.5));
                    }
                    None => {
                        ui.label(
                            RichText::new("not connected (optional)")
                                .color(theme::faint())
                                .size(12.5),
                        );
                    }
                }
            });
        }
    }

    /// The values, each edited at full size (a multiline one under its label), a seed with its mode and ↺; answers
    /// whether one changed, and sets `want` to a folder whose file list a value asked for.
    fn value_inputs(
        &self,
        ui: &mut egui::Ui,
        n: &mut ENode,
        picks: &mut Choices,
        scope: &vars::Scope,
        want: &mut Option<String>,
    ) -> bool {
        let values: Vec<&InputSpec> = self
            .t
            .inputs
            .iter()
            .filter(|i| !matches!(i.kind, InputKind::Wire { .. }))
            .collect();
        if values.is_empty() {
            return false;
        }
        let mut changed = false;
        theme::section(ui, "Values");
        for inp in values {
            if inp.ui.multiline {
                self.text_label(ui, n, inp);
            }
            ui.horizontal(|ui| {
                if crate::editor::is_seed(inp) {
                    let ran = self.ran_seeds.get(&(self.id, inp.name.clone())).copied();
                    changed |= seed_label(ui, n, self.id, inp, self.bad(inp), ran);
                } else if !inp.ui.multiline {
                    changed |= self.value_label(ui, n, inp);
                }
                changed |= self.value(ui, n, inp, want);
            });
            // a text with choices or variables: what the next run sends, and how its picks are drawn
            if let Some(pixelago_protocol::Input::Text(t)) = n.lits.get(&inp.name)
                && (choices::has_choices(t) || vars::has_refs(t))
            {
                let value_node = crate::editor::values::is_value(&n.kind);
                changed |= choices_rows(ui, self.id, &inp.name, t, picks, scope, value_node);
            }
        }
        changed
    }

    /// One value's widget (or what it comes from, or a button to set it); answers whether it changed.
    fn value(&self, ui: &mut egui::Ui, n: &mut ENode, inp: &InputSpec, want: &mut Option<String>) -> bool {
        let id = self.id;
        let w = ui.available_width().max(120.0);
        // a value its type ignores while a wire is in (Empty latent's size, with an image wired)
        if let Some(by) = inp
            .ui
            .unused_when
            .as_ref()
            .filter(|by| self.wires.iter().any(|x| x.to.0 == id && &x.to.1 == *by))
        {
            ui.label(
                RichText::new(format!("from the {}", by.replace('_', " ")))
                    .color(theme::faint())
                    .size(12.5),
            );
            false
        } else if n.idle(inp) && n.lits.contains_key(&inp.name) {
            // (for another choice: greyed, still set, untouchable)
            let v = n.lits.get_mut(&inp.name).unwrap();
            ui.add_enabled_ui(false, |ui| {
                value_widget(
                    ui,
                    egui::Id::new(("prop", id, &inp.name)),
                    inp,
                    v,
                    self.files,
                    self.families,
                    w,
                    8,
                    None,
                )
            });
            false
        } else if let Some(v) = n.lits.get_mut(&inp.name) {
            let out = value_widget(
                ui,
                egui::Id::new(("prop", id, &inp.name)),
                inp,
                v,
                self.files,
                self.families,
                w,
                8,
                None,
            );
            if out.want_files.is_some() {
                *want = out.want_files;
            }
            out.changed
        } else if ui.button("set").clicked()
            && let Some(d) = crate::editor::default_lit(inp)
        {
            n.lits.insert(inp.name.clone(), d);
            true
        } else {
            false
        }
    }
}

/// A seed's control: what it does after each run; answers whether it was changed.
/// A text's choices and variables: the text the next run sends (not for a value node, whose text is picked in the
/// field it feeds), and (when something in it is picked) the workflow's choices seed with what it does after each run
/// and a button for new picks.
pub(super) fn choices_rows(
    ui: &mut egui::Ui,
    id: u32,
    name: &str,
    text: &str,
    picks: &mut Choices,
    scope: &vars::Scope,
    value_node: bool,
) -> bool {
    let mut changed = false;
    if !value_node {
        ui.horizontal_top(|ui| {
            // (the label's line level with the text's first)
            ui.allocate_ui_with_layout(vec2(118.0, 0.0), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.set_min_width(118.0);
                ui.label(RichText::new("next run").color(theme::faint()).size(12.5));
            });
            let next = vars::resolve_text(text, &scope.with_seed(picks.seed), id, name);
            ui.add(
                egui::Label::new(RichText::new(next).color(theme::muted()).size(12.5))
                    .selectable(true)
                    .wrap(),
            );
        });
    }
    let picked = choices::has_choices(text) || vars::names_in(text).iter().any(|n| scope.is_picked(n));
    // (the Variables tab asks with no text: its row is always shown)
    if !picked && !text.is_empty() {
        return changed;
    }
    // as a seed's row: its label, the mode button and the dice (new picks) after it, then the seed (one for all of
    // this workflow's texts)
    let key = egui::Id::new(("choices", id, name));
    let side = crate::widgets::seed_side(26.0);
    ui.horizontal(|ui| {
        let col = ui.allocate_ui_with_layout(
            vec2(118.0, 26.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(118.0);
                let l = ui
                    .add(egui::Label::new(RichText::new("choices").color(theme::faint()).size(12.5)).selectable(false));
                let l = l.on_hover_text("The seed the picks are drawn from, shared by all of this workflow's texts");
                let y = ui.max_rect().center().y;
                let br = egui::Rect::from_min_size(egui::pos2(l.rect.right() + 4.0, y - side / 2.0), vec2(side, side));
                if let Some(c) = crate::widgets::seed_button(ui, key, br, picks.ctl, 1.0)
                    && c != picks.ctl
                {
                    picks.ctl = c;
                    changed = true;
                }
                br
            },
        );
        let dice = col.inner.translate(vec2(side + 2.0, 0.0));
        let p = ui.painter().clone();
        let tip = "New picks: a new seed, other picks for the next run";
        if crate::widgets::icon_button(
            ui,
            key.with("dice"),
            dice,
            crate::icons::Icon::Dice,
            tip,
            ui.is_enabled(),
            1.0,
            &p,
        ) {
            // (a new seed from the clock and the old one: different every time)
            let t = (ui.input(|i| i.time) * 1e6) as u64;
            picks.seed = choices::text_seed(picks.seed ^ t, id, name) % (Choices::MAX + 1);
            changed = true;
        }
        let spec = InputSpec {
            name: "seed".into(),
            kind: InputKind::Num {
                lo: 0,
                hi: Choices::MAX as i64,
            },
            ui: Default::default(),
        };
        let mut v = pixelago_protocol::Input::Num(picks.seed as i64);
        let w = ui.available_width().max(120.0);
        let none = HashMap::new();
        let out = value_widget(ui, key.with("seed"), &spec, &mut v, &none, &HashMap::new(), w, 1, None);
        if out.changed
            && let pixelago_protocol::Input::Num(x) = v
        {
            picks.seed = x.clamp(0, Choices::MAX as i64) as u64;
            changed = true;
        }
    });
    changed
}

/// "New picks": a new choices seed, so other picks for the next run (for node `id`'s text `name`). Whether clicked.
pub(super) fn new_picks(ui: &mut egui::Ui, picks: &mut Choices, id: u32, name: &str) -> bool {
    let clicked = ui
        .button("New picks")
        .on_hover_text("A new seed: other picks for the next run")
        .clicked();
    if clicked {
        // (a new seed from the clock and the old one: different every time)
        let t = (ui.input(|i| i.time) * 1e6) as u64;
        picks.seed = choices::text_seed(picks.seed ^ t, id, name) % (Choices::MAX + 1);
    }
    clicked
}

/// A seed's label, then (as on the node) its mode button and, while the field shows another seed than the last run
/// sent (`ran`), ↺ to go back to it: always for a fixed seed, while the row is hovered for one that moves on after
/// each run. Whether one changed the node.
fn seed_label(ui: &mut egui::Ui, n: &mut ENode, id: u32, inp: &InputSpec, bad: bool, ran: Option<i64>) -> bool {
    let c = if bad { theme::err_text() } else { theme::text_body() };
    let now = n.seeds.get(&inp.name).copied().unwrap_or_default();
    let side = crate::widgets::seed_side(26.0);
    let key = egui::Id::new(("panel seed", id, &inp.name));
    let mut changed = false;
    let col = ui.allocate_ui_with_layout(
        vec2(118.0, 26.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(118.0);
            let l = ui.scope(|ui| {
                // (room kept for the two buttons: a long label is cut short before them)
                ui.set_max_width(118.0 - 2.0 * (side + 4.0));
                ui.add(
                    egui::Label::new(RichText::new(inp.label()).color(c).size(12.5))
                        .truncate()
                        .selectable(false),
                )
            });
            if let Some(h) = &inp.ui.help {
                l.inner.on_hover_text(h);
            }
            let y = ui.max_rect().center().y;
            let br = egui::Rect::from_min_size(
                egui::pos2(l.response.rect.right() + 4.0, y - side / 2.0),
                vec2(side, side),
            );
            if let Some(m) = crate::widgets::seed_button(ui, key, br, now, 1.0) {
                changed |= n.pick_seed(inp, m);
            }
            br
        },
    );
    let br = col.inner;
    let shows = match n.lits.get(&inp.name) {
        Some(pixelago_protocol::Input::Num(v)) => ran.filter(|r| r != v),
        _ => None,
    };
    let row = egui::Rect::from_x_y_ranges(
        col.response.rect.left()..=ui.clip_rect().right(),
        col.response.rect.y_range(),
    );
    if let Some(last) = shows
        && (now == crate::editor::SeedCtl::Fixed || ui.rect_contains_pointer(row))
    {
        let rr = br.translate(vec2(side + 2.0, 0.0));
        let p = ui.painter().clone();
        if crate::widgets::last_seed_button(ui, key, rr, last, ui.is_enabled(), 1.0, &p) {
            n.lits.insert(inp.name.clone(), pixelago_protocol::Input::Num(last));
            n.seeds.remove(&inp.name);
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Rect, pos2};
    use pixelago_protocol::{Input, InputUi};

    /// The Node tab's seed row, as on the node: its mode button after its label, which opens the modes' menu, and ↺
    /// while the field shows another seed than the last run sent (a fixed seed's always, a moving one's while the row
    /// is hovered), which goes back to it and fixes it.
    #[test]
    fn the_panels_seed_row_has_the_nodes_mode_button_and_last_seed() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let inp = InputSpec {
            name: "seed".into(),
            kind: InputKind::Num { lo: 0, hi: 99 },
            ui: InputUi::default(),
        };
        let mut n = ENode::default();
        n.lits.insert("seed".into(), Input::Num(5));
        let key = egui::Id::new(("panel seed", 7u32, "seed"));
        let frame = |n: &mut ENode, events: Vec<egui::Event>| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                events,
                ..Default::default()
            };
            let mut changed = false;
            let _ = ctx.run_ui(raw, |ui| {
                ui.horizontal(|ui| {
                    changed = seed_label(ui, n, 7, &inp, false, Some(3));
                    ui.label("the field");
                });
            });
            (
                changed,
                ctx.read_response(key.with("seed mode")).map(|r| r.rect),
                ctx.read_response(key.with("last seed")).map(|r| r.rect),
            )
        };
        let click = |p: Pos2| {
            vec![
                egui::Event::PointerMoved(p),
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ]
        };
        let (_, mode, last) = frame(&mut n, vec![]);
        let (mode, last) = (mode.expect("a mode button"), last.expect("↺ for a fixed seed"));
        assert!(
            last.left() > mode.right() && mode.right() < 118.0,
            "after the label, in its column"
        );
        // the mode button opens its menu
        frame(&mut n, click(mode.center()));
        assert!(egui::Popup::is_any_open(&ctx), "the modes' menu");
        frame(
            &mut n,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        // a moving seed: ↺ only while the row is hovered
        n.seeds.insert("seed".into(), crate::editor::SeedCtl::Random);
        frame(&mut n, vec![egui::Event::PointerMoved(pos2(390.0, 190.0))]);
        assert!(frame(&mut n, vec![]).2.is_none(), "no ↺ away from the row");
        frame(&mut n, vec![egui::Event::PointerMoved(pos2(300.0, mode.center().y))]);
        let (_, _, last) = frame(&mut n, vec![]);
        let last = last.expect("↺ while the row is hovered");
        // a click on ↺: the last run's seed, fixed
        let (changed, ..) = frame(&mut n, click(last.center()));
        assert!(changed);
        assert_eq!(n.lits["seed"], Input::Num(3));
        assert!(!n.seeds.contains_key("seed"), "fixed");
        frame(&mut n, vec![]);
        assert!(
            frame(&mut n, vec![]).2.is_none(),
            "no ↺ once the field shows the last run's seed"
        );
    }
}
