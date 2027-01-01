//! The selection toolbar: a bar of icons floating above what is selected (Preferences, Canvas: "Toolbar above the
//! selection"). It replaces the right-click menus of nodes and groups.
//! - Nodes: delete, header colour, rename (one node), show in Properties, collapse, bypass, lock; with several selected,
//!   group and align too;
//!   ⋮ holds mute, duplicate, fields as inputs, the clipboard, group and align.
//! - A group: delete, colour, rename, fit to its nodes, lock; select, bypass or mute the nodes inside.
//! - A note: delete, colour.
//!
//! It follows the selection as the view moves, sits below it when there is no room above (under the run bar), and
//! keeps out of the way while anything is dragged, but for a resize, so it stays with what is being resized.

use egui::{Color32, Rect, RichText, Sense, Stroke, pos2, vec2};

use super::{App, Tab};
use crate::canvas::{ALIGNS, Command, GroupCmd, NoteCmd};
use crate::editor::Mode;
use crate::icons::Icon;
use crate::keys::{Action, label};
use crate::theme;

/// A button's size, the bar's padding, and the gap between the bar and the selection.
const BTN: egui::Vec2 = egui::vec2(30.0, 28.0);
const PAD: f32 = 3.0;
const GAP: f32 = 10.0;

/// What a slot on the bar is: a button (its icon, name, action, whether it is on, whether it would do nothing
/// (drawn faint), a colour swatch in place of the icon), or a separator.
enum Slot {
    Btn {
        icon: Icon,
        tip: String,
        act: Act,
        on: bool,
        dim: bool,
        swatch: Option<Color32>,
    },
    Sep,
}

fn btn(icon: Icon, tip: impl Into<String>, act: Act) -> Slot {
    Slot::Btn {
        icon,
        tip: tip.into(),
        act,
        on: false,
        dim: false,
        swatch: None,
    }
}

fn toggle(icon: Icon, tip: impl Into<String>, act: Act, on: bool) -> Slot {
    Slot::Btn {
        icon,
        tip: tip.into(),
        act,
        on,
        dim: false,
        swatch: None,
    }
}

fn swatch(tip: &str, c: Color32) -> Slot {
    Slot::Btn {
        icon: Icon::Nodes,
        tip: tip.into(),
        act: Act::Colour,
        on: false,
        dim: false,
        swatch: Some(c),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Delete,
    Info,
    Colour,
    Collapse,
    Bypass,
    Mute,
    Duplicate,
    Group,
    Align,
    More,
    Rename,
    Fit,
    Lock,
    SelectNodes,
}

impl Act {
    /// The buttons that open a popup rather than act.
    fn pops(self) -> bool {
        matches!(self, Act::Colour | Act::Align | Act::More)
    }
}

/// Draws the bar for `slots` over `sel` (screen), inside `canvas`; answers the button clicked and the popup buttons'
/// responses (to show their popups under).
fn draw_bar(ui: &mut egui::Ui, canvas: Rect, sel: Rect, slots: &[Slot]) -> (Option<Act>, Vec<(Act, egui::Response)>) {
    let w: f32 = slots
        .iter()
        .map(|s| if matches!(s, Slot::Sep) { 7.0 } else { BTN.x + 2.0 })
        .sum::<f32>()
        - 2.0
        + PAD * 2.0;
    let h = BTN.y + PAD * 2.0;
    // above the selection, centred on it; below it when the top of the canvas (the run bar) is in the way
    let x = (sel.center().x - w / 2.0).clamp(canvas.left() + 8.0, (canvas.right() - 8.0 - w).max(canvas.left() + 8.0));
    let above = sel.top() - GAP - h;
    let y = if above >= canvas.top() + 56.0 {
        above
    } else {
        (sel.bottom() + GAP).min(canvas.bottom() - h - 8.0)
    };
    let bar = Rect::from_min_size(pos2(x.round(), y.round()), vec2(w, h));
    // (the bar takes the pointer: nothing reaches the canvas under it)
    ui.interact(bar, ui.id().with("selection toolbar"), Sense::click_and_drag());
    let p = ui.painter_at(canvas);
    p.add(
        egui::Shadow {
            offset: [0, 2],
            blur: 10,
            spread: 0,
            color: Color32::from_black_alpha(70),
        }
        .as_shape(bar, 8),
    );
    p.rect_filled(bar, 8.0, theme::panel());
    p.rect_stroke(bar, 8.0, Stroke::new(1.0, theme::hair()), egui::StrokeKind::Inside);
    let mut at = bar.left() + PAD;
    let mut clicked = None;
    let mut popups = Vec::new();
    for slot in slots {
        match slot {
            Slot::Sep => {
                p.vline(
                    at + 2.5,
                    (bar.center().y - 9.0)..=(bar.center().y + 9.0),
                    Stroke::new(1.0, theme::hair_strong()),
                );
                at += 7.0;
            }
            Slot::Btn {
                icon,
                tip,
                act,
                on,
                dim,
                swatch,
            } => {
                let r = Rect::from_min_size(pos2(at, bar.top() + PAD), BTN);
                at += BTN.x + 2.0;
                let resp = ui.interact(r, ui.id().with(("selbar", *act as u8)), Sense::click());
                let open = act.pops() && egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
                let lit = resp.hovered() || open;
                if *on || open {
                    p.rect_filled(r, 5.0, theme::raised_hi());
                } else if resp.hovered() {
                    p.rect_filled(r, 5.0, theme::raised());
                }
                if let Some(c) = swatch {
                    let sw = Rect::from_center_size(r.center(), vec2(14.0, 14.0));
                    p.rect_filled(sw, 3.0, *c);
                    p.rect_stroke(
                        sw,
                        3.0,
                        Stroke::new(1.0, if lit { theme::text() } else { theme::hair_strong() }),
                        egui::StrokeKind::Outside,
                    );
                } else {
                    let color = if *dim {
                        theme::hair_strong()
                    } else if *act == Act::Bypass && *on {
                        theme::BYPASS
                    } else if *on || lit {
                        theme::text()
                    } else {
                        theme::muted()
                    };
                    crate::icons::paint(&p, r.center(), *icon, color, 18.0);
                }
                let resp = resp.on_hover_text(tip.as_str());
                if act.pops() {
                    popups.push((*act, resp));
                } else if resp.clicked() {
                    clicked = Some(*act);
                }
            }
        }
    }
    (clicked, popups)
}

/// A name with its key after it, if it has one: "Bypass (Ctrl+B)".
fn with_key(name: &str, a: Action) -> String {
    let k = label(a);
    if k.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({k})")
    }
}

fn keys(k: &str) -> RichText {
    RichText::new(k).font(theme::mono(11.0)).color(theme::faint())
}

impl App {
    /// The toolbar, when nodes or a group are selected and nothing is being dragged (a resize aside).
    pub(super) fn selection_toolbar(&mut self, ui: &mut egui::Ui) {
        if !self.shell.settings.sel_toolbar || self.tab().canvas.busy() {
            return;
        }
        if let Some(id) = self.tab().canvas.picked_group() {
            self.group_toolbar(ui, id);
        } else if let Some(id) = self.tab().canvas.picked_note() {
            self.note_toolbar(ui, id);
        } else {
            self.node_toolbar(ui);
        }
    }

    /// The bar over a selected group.
    fn group_toolbar(&mut self, ui: &mut egui::Ui, id: u32) {
        let canvas = ui.max_rect();
        let Some(sel) = self.tab().canvas.group_screen_rect(&self.tab().graph, id) else {
            return;
        };
        let Some((colour, locked)) = self
            .tab()
            .graph
            .groups
            .iter()
            .find(|g| g.id == id)
            .map(|g| (g.color, g.locked))
        else {
            return;
        };
        if !sel.intersects(canvas) {
            return;
        }
        let inside = self.tab().canvas.group_nodes(&self.tab().graph, &self.cat, id);
        let all = |m: Mode| {
            !inside.is_empty()
                && inside
                    .iter()
                    .all(|i| self.tab().graph.node(*i).is_some_and(|n| n.mode == m))
        };
        let (bypassed, muted) = (all(Mode::Bypass), all(Mode::Mute));
        let slots = [
            Slot::Btn {
                icon: Icon::Trash,
                tip: if locked {
                    "Unlock the group to remove it".into()
                } else {
                    with_key("Remove the group", Action::Delete)
                },
                act: Act::Delete,
                on: false,
                dim: locked,
                swatch: None,
            },
            Slot::Sep,
            swatch("Colour", theme::group_color(colour)),
            btn(Icon::Rename, "Rename (double-click the title)", Act::Rename),
            btn(Icon::Fit, "Fit to its nodes", Act::Fit),
            toggle(
                Icon::Lock,
                if locked {
                    "Unlock"
                } else {
                    "Lock: it cannot be moved, resized or removed"
                },
                Act::Lock,
                locked,
            ),
            Slot::Sep,
            btn(Icon::SelectNodes, "Select its nodes", Act::SelectNodes),
            toggle(Icon::Bypass, "Bypass its nodes", Act::Bypass, bypassed),
            toggle(Icon::Mute, "Mute its nodes", Act::Mute, muted),
        ];
        let (clicked, popups) = draw_bar(ui, canvas, sel, &slots);
        let mut cmd = match clicked {
            Some(Act::Delete) => Some(GroupCmd::Remove),
            Some(Act::Rename) => Some(GroupCmd::Rename),
            Some(Act::Fit) => Some(GroupCmd::Fit),
            Some(Act::Lock) => Some(GroupCmd::Lock),
            Some(Act::SelectNodes) => Some(GroupCmd::SelectNodes),
            Some(Act::Bypass) => Some(GroupCmd::Mode(Mode::Bypass)),
            Some(Act::Mute) => Some(GroupCmd::Mode(Mode::Mute)),
            _ => None,
        };
        for (_, resp) in &popups {
            egui::Popup::menu(resp)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.label(RichText::new("Colour").color(theme::faint()).size(11.5));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for i in 0..theme::GROUP_COLORS.len() as u8 {
                            let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                            ui.painter().circle_filled(r.center(), 7.0, theme::group_color(i));
                            if colour == i || resp.hovered() {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    9.5,
                                    Stroke::new(1.5, if colour == i { theme::text() } else { theme::muted() }),
                                );
                            }
                            if resp.clicked() {
                                cmd = Some(GroupCmd::Color(i));
                                ui.close();
                            }
                        }
                    });
                });
        }
        if let Some(c) = cmd
            && let t = &mut self.tabs[self.cur]
            && t.canvas.group_command(&mut t.graph, &self.cat, id, c)
        {
            self.sync_json();
        }
    }

    /// The bar over a selected note.
    fn note_toolbar(&mut self, ui: &mut egui::Ui, id: u32) {
        let canvas = ui.max_rect();
        let Some(sel) = self.tab().canvas.note_screen_rect(&self.tab().graph, id) else {
            return;
        };
        let Some(colour) = self.tab().graph.notes.iter().find(|n| n.id == id).map(|n| n.color) else {
            return;
        };
        if !sel.intersects(canvas) {
            return;
        }
        let slots = [
            btn(Icon::Trash, with_key("Remove the note", Action::Delete), Act::Delete),
            Slot::Sep,
            swatch("Colour", theme::note_colors(colour).1),
        ];
        let (clicked, popups) = draw_bar(ui, canvas, sel, &slots);
        let mut cmd = matches!(clicked, Some(Act::Delete)).then_some(NoteCmd::Remove);
        for (_, resp) in &popups {
            egui::Popup::menu(resp)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.label(RichText::new("Colour").color(theme::faint()).size(11.5));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (i, (name, card, strip)) in theme::note_palette().iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                            let sw = r.shrink(3.0);
                            ui.painter().rect_filled(sw, 3.0, *card);
                            ui.painter().rect_filled(
                                Rect::from_min_size(sw.min, vec2(sw.width(), 6.0)),
                                egui::CornerRadius {
                                    nw: 3,
                                    ne: 3,
                                    sw: 0,
                                    se: 0,
                                },
                                *strip,
                            );
                            let ring = if colour as usize == i {
                                theme::text()
                            } else if resp.hovered() {
                                theme::muted()
                            } else {
                                theme::hair_strong()
                            };
                            ui.painter().rect_stroke(
                                sw,
                                3.0,
                                Stroke::new(if colour as usize == i { 1.5 } else { 1.0 }, ring),
                                egui::StrokeKind::Outside,
                            );
                            if resp.on_hover_text(*name).clicked() {
                                cmd = Some(NoteCmd::Color(i as u8));
                                ui.close();
                            }
                        }
                    });
                });
        }
        if let Some(c) = cmd
            && let t = &mut self.tab_mut()
            && t.canvas.note_command(&mut t.graph, id, c)
        {
            self.sync_json();
        }
    }

    /// The bar over the selected nodes.
    fn node_toolbar(&mut self, ui: &mut egui::Ui) {
        let canvas = ui.max_rect();
        let Some(sel) = self.tab().canvas.selection_rect(&self.tab().graph, &self.cat) else {
            return;
        };
        if !sel.intersects(canvas) {
            return;
        }
        let ids: Vec<u32> = self.selection();
        let many = ids.len() >= 2;
        let all =
            |f: &dyn Fn(&crate::editor::ENode) -> bool| ids.iter().all(|id| self.tab().graph.node(*id).is_some_and(f));
        let collapsed = all(&|n| n.collapsed);
        let bypassed = all(&|n| n.mode == Mode::Bypass);
        let muted = all(&|n| n.mode == Mode::Mute);
        let locked = all(&|n| n.locked);
        let kind = |n: &crate::editor::ENode| n.spec(&self.cat).and_then(|t| t.kind.clone());
        let own_colour = all(&|n| theme::own_color(n.color, kind(n).as_deref()).is_none());
        // the first selected node's header colour, as a swatch
        let first = ids.first().and_then(|id| self.tab().graph.node(*id));
        let header = first.map_or(theme::kind_color(None), |n| {
            theme::node_color(n.color, n.spec(&self.cat).and_then(|t| t.kind.as_deref()))
        });
        // a single node's value fields: each shown as a widget or as a socket, and whether a wire comes in
        let fields: Vec<(String, String, bool, bool)> = match first
            .filter(|n| !many && !crate::editor::values::is_value(&n.kind))
        {
            Some(n) => {
                let on = crate::editor::values::sockets(&n.kind);
                // (its type as its family resolves it: its family's fields too)
                self.cat
                    .get(crate::editor::values::base_kind(
                        n.resolved.0.as_deref().unwrap_or(&n.kind),
                    ))
                    .map_or(vec![], |t| {
                        t.inputs
                            .iter()
                            .enumerate()
                            // (a field with a wired twin is a socket while the twin is wired, not by choice)
                            .filter(|(k, i)| !crate::editor::is_wire(i) && crate::editor::values::twin(t, *k).is_none())
                            .map(|(_, i)| i)
                            .map(|i| {
                                (
                                    i.name.clone(),
                                    i.label().to_string(),
                                    on.contains(&i.name),
                                    self.tab()
                                        .graph
                                        .wires
                                        .iter()
                                        .any(|w| w.to.0 == n.id && w.to.1 == i.name),
                                )
                            })
                            .collect()
                    })
            }
            None => vec![],
        };
        let mut slots = vec![
            Slot::Btn {
                icon: Icon::Trash,
                tip: if locked {
                    "Unlock to delete".into()
                } else {
                    with_key("Delete", Action::Delete)
                },
                act: Act::Delete,
                on: false,
                dim: locked,
                swatch: None,
            },
            Slot::Sep,
            swatch("Header colour", header),
        ];
        if !many {
            slots.push(btn(Icon::Rename, "Rename", Act::Rename));
        }
        slots.extend([
            btn(Icon::Info, "Show in Properties", Act::Info),
            toggle(
                Icon::Collapse,
                with_key("Collapse", Action::Collapse),
                Act::Collapse,
                collapsed,
            ),
            toggle(Icon::Bypass, with_key("Bypass", Action::Bypass), Act::Bypass, bypassed),
            toggle(
                Icon::Lock,
                if locked {
                    "Unlock"
                } else {
                    "Lock: it cannot be moved, resized or deleted"
                },
                Act::Lock,
                locked,
            ),
        ]);
        if many {
            slots.push(Slot::Sep);
            slots.push(btn(
                Icon::Group,
                with_key("Group the selection", Action::Group),
                Act::Group,
            ));
            slots.push(btn(Icon::Align, "Align", Act::Align));
        }
        slots.push(Slot::Sep);
        slots.push(btn(Icon::More, "More", Act::More));
        let (clicked, popups) = draw_bar(ui, canvas, sel, &slots);

        let mut command: Option<Command> = None;
        let mut colour: Option<Option<u8>> = None;
        let mut clip: Option<egui::ViewportCommand> = None;
        let mut picked: Option<Act> = None;
        let mut socket: Option<(String, bool)> = None;
        let mut value_for: Option<String> = None;
        // (for one that loads a file: another, and a mask for its image)
        let one = self.tab().graph.node(ids[0]).filter(|_| !many);
        let loads = one.and_then(|n| crate::editor::loads(&n.kind));
        let masks = one.is_some_and(super::mask::takes_mask);
        let connected = self.connected;
        let (mut choose, mut paint) = (false, false);
        for (act, resp) in &popups {
            let popup = egui::Popup::menu(resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            match act {
                Act::Colour => {
                    popup.show(|ui| {
                        ui.label(RichText::new("Header colour").color(theme::faint()).size(11.5));
                        // three by three: the eight colours, then the kind's own (a reset, dimmed while every
                        // node selected has it)
                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                        for row in 0..3 {
                            ui.horizontal(|ui| {
                                for k in row * 3..row * 3 + 3 {
                                    let Some((name, c)) = theme::NODE_COLORS.get(k) else {
                                        if let Some(c) = reset_swatch(ui, own_colour) {
                                            colour = Some(c);
                                        }
                                        continue;
                                    };
                                    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                                    ui.painter().rect_filled(r.shrink(2.0), 3.0, *c);
                                    if resp.hovered() {
                                        ui.painter().rect_stroke(
                                            r,
                                            4.0,
                                            Stroke::new(1.5, theme::text()),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    if resp.on_hover_text(*name).clicked() {
                                        colour = Some(Some(k as u8));
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                }
                Act::Align => {
                    popup.show(|ui| {
                        for (a, name) in ALIGNS {
                            if ui.button(name).clicked() {
                                command = Some(Command::Align(a));
                                ui.close();
                            }
                        }
                    });
                }
                _ => {
                    popup.show(|ui| {
                        if let Some(kind) = loads {
                            let text = match kind {
                                "audio" => "Choose Sound…",
                                "video" => "Choose Video…",
                                _ => "Choose Image…",
                            };
                            if ui.add_enabled(connected, egui::Button::new(text)).clicked() {
                                choose = true;
                                ui.close();
                            }
                            if masks && ui.add_enabled(connected, egui::Button::new("Paint mask…")).clicked() {
                                paint = true;
                                ui.close();
                            }
                            ui.separator();
                        }
                        if ui
                            .add(
                                egui::Button::new("Mute")
                                    .selected(muted)
                                    .shortcut_text(keys(&label(Action::Mute))),
                            )
                            .clicked()
                        {
                            picked = Some(Act::Mute);
                            ui.close();
                        }
                        if ui
                            .add(egui::Button::new("Duplicate").shortcut_text(keys(&label(Action::Duplicate))))
                            .clicked()
                        {
                            picked = Some(Act::Duplicate);
                            ui.close();
                        }
                        if !fields.is_empty() {
                            ui.menu_button("Fields as inputs", |ui| {
                                ui.label(RichText::new("Show as a socket").color(theme::faint()).size(11.5));
                                for (name, label, on, _) in &fields {
                                    let mut v = *on;
                                    if ui.checkbox(&mut v, label.as_str()).changed() {
                                        socket = Some((name.clone(), v));
                                    }
                                }
                                let free: Vec<_> = fields.iter().filter(|f| f.2 && !f.3).collect();
                                if !free.is_empty() {
                                    ui.separator();
                                    for (name, label, ..) in free {
                                        if ui
                                            .button(format!("Value node for {label}"))
                                            .on_hover_text("Or double-click the socket")
                                            .clicked()
                                        {
                                            value_for = Some(name.clone());
                                            ui.close();
                                        }
                                    }
                                }
                            });
                        }
                        ui.separator();
                        for (label, key, cmd) in [
                            ("Copy", "Ctrl+C", egui::ViewportCommand::RequestCopy),
                            ("Cut", "Ctrl+X", egui::ViewportCommand::RequestCut),
                            ("Paste", "Ctrl+V", egui::ViewportCommand::RequestPaste),
                        ] {
                            if ui.add(egui::Button::new(label).shortcut_text(keys(key))).clicked() {
                                clip = Some(cmd);
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui
                            .add_enabled(
                                many,
                                egui::Button::new("Group the selection").shortcut_text(keys(&label(Action::Group))),
                            )
                            .clicked()
                        {
                            command = Some(Command::Group);
                            ui.close();
                        }
                        ui.add_enabled_ui(many, |ui| {
                            ui.menu_button("Align", |ui| {
                                for (a, name) in ALIGNS {
                                    if ui.button(name).clicked() {
                                        command = Some(Command::Align(a));
                                        ui.close();
                                    }
                                }
                            });
                        });
                    });
                }
            }
        }
        if choose {
            self.shared.choose = Some(ids[0]);
            ui.ctx().request_repaint();
        }
        if paint {
            self.paint_mask(ids[0]);
        }
        if let Some(act) = clicked.or(picked) {
            match act {
                Act::Delete => command = Some(Command::Delete),
                Act::Collapse => command = Some(Command::Collapse),
                Act::Bypass => command = Some(Command::Bypass),
                Act::Mute => command = Some(Command::Mute),
                Act::Lock => command = Some(Command::Lock),
                Act::Group => command = Some(Command::Group),
                Act::Duplicate => self.duplicate(),
                Act::Rename => {
                    if let Some(id) = ids.first() {
                        self.tab_mut().canvas.rename_node(*id);
                    }
                }
                Act::Info => {
                    self.right_tab = Tab::Node;
                    self.shell.settings.right_open = true;
                    self.shell.settings.right_tab = Tab::Node.key().into();
                    self.store_settings();
                }
                _ => {}
            }
        }
        if let Some(c) = colour {
            for id in &ids {
                let kind = self
                    .tab()
                    .graph
                    .node(*id)
                    .and_then(|n| n.spec(&self.cat))
                    .and_then(|t| t.kind.clone());
                if let Some(n) = self.tab_mut().graph.node_mut(*id) {
                    n.color = theme::own_color(c, kind.as_deref());
                }
            }
            self.sync_json();
        }
        if let Some(id) = ids.first().copied().filter(|_| socket.is_some() || value_for.is_some()) {
            if let Some((name, on)) = socket {
                self.tab_mut().graph.set_socket(id, &name, on);
            }
            if let Some(name) = value_for {
                self.tab_mut().canvas.make_value = Some((id, name));
            }
            crate::editor::values::ensure(&mut self.cat, &self.tabs[self.cur].graph, &mut self.shared.port_names);
            self.sync_json();
        }
        if let Some(cmd) = clip {
            ui.ctx().send_viewport_cmd(cmd);
        }
        if let Some(c) = command
            && let t = &mut self.tabs[self.cur]
            && t.canvas.command(&mut t.graph, &self.cat, c)
        {
            self.sync_json();
        }
    }
}

/// The header colour menu's ninth place: the kind's own colour, as a reset (an outlined square with a circular arrow);
/// dimmed and not clickable while every node selected already has it (`own`). Answers the colour picked (None: the
/// kind's), once clicked.
fn reset_swatch(ui: &mut egui::Ui, own: bool) -> Option<Option<u8>> {
    let sense = if own { Sense::hover() } else { Sense::click() };
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), sense);
    let hot = !own && resp.hovered();
    let (edge, inset) = if hot {
        (Stroke::new(1.5, theme::text()), 0.0)
    } else {
        (Stroke::new(1.0, theme::hair_strong()), 2.0)
    };
    ui.painter()
        .rect_stroke(r.shrink(inset), 3.0, edge, egui::StrokeKind::Inside);
    let ink = if own { theme::faint() } else { theme::text() };
    crate::icons::paint(ui.painter(), r.center(), crate::icons::Icon::Reset, ink, 14.0);
    if resp.on_hover_text("Reset colour").clicked() {
        ui.close();
        return Some(None);
    }
    None
}
