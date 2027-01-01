//! The canvas's input: the wheel's zoom, drags (started, going on, ended), clicks, double-clicks, right-clicks and
//! keys.

use egui::{PointerButton, Pos2, Rect, Vec2, pos2, vec2};

use super::{
    Canvas, Command, Drag, DragFrom, End, Hit, Item, Part, Search, Shared, ZOOM_MAX, ZOOM_MIN, extras, on_grid,
    wire_port,
};
use crate::editor::{Catalog, EGraph, HEADER_H, MIN_W};

impl Canvas {
    /// The wheel or a pinch zooms at the cursor (only when the canvas itself is under the pointer, `on_top`, not a
    /// drop-down or window above it).
    pub(super) fn wheel_zoom(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        rect: Rect,
        pointer: Option<Pos2>,
        on_top: bool,
        sh: &Shared,
    ) {
        if resp.hovered() && on_top && self.search.is_none() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let f = (scroll * 0.0018 * sh.prefs.zoom_sensitivity).exp() * pinch;
            if (f - 1.0).abs() > 1e-4
                && let Some(p) = pointer
            {
                let w = self.world(rect, p);
                self.zoom = (self.zoom * f).clamp(ZOOM_MIN, ZOOM_MAX);
                self.pan = p - rect.min - w.to_vec2() * self.zoom;
            }
        }
    }

    /// A drag starts: what it takes hold of (the view, the minimap, a wire, nodes, a node's corner, a dot, a group, a
    /// note, or a selection box); answers whether the graph changed (a wire picked up from its input).
    pub(super) fn drag_start(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        rect: Rect,
        g: &mut EGraph,
        cat: &Catalog,
        shift: bool,
    ) -> bool {
        let mut changed = false;
        self.unplugged = None;
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(rect.center());
        let on_map = self.mm.as_ref().is_some_and(|m| m.frame.contains(origin));
        self.drag = if resp.dragged_by(PointerButton::Secondary) || resp.dragged_by(PointerButton::Middle) {
            Drag::Pan
        } else if on_map {
            Drag::Minimap
        } else {
            match self.hit(rect, g, cat, origin) {
                // Shift on a wired output: all its wires, to move to another output
                Hit::Out(id, slot, _) if shift && g.wires.iter().any(|w| w.from == (id, slot)) => Drag::Fan {
                    from: (id, slot),
                    tos: g
                        .wires
                        .iter()
                        .filter(|w| w.from == (id, slot))
                        .filter_map(|w| {
                            let t = g.node(w.to.0)?.spec(cat)?;
                            let port = wire_port(&t.inputs.iter().find(|i| i.name == w.to.1)?.kind)?;
                            Some((w.to.clone(), port))
                        })
                        .collect(),
                    snap: None,
                },
                Hit::Out(id, slot, port) => Drag::Wire {
                    from: (id, slot),
                    port,
                    via: vec![],
                    snap: None,
                },
                Hit::In(id, name, port) => match g.wires.iter().position(|w| w.to == (id, name.clone())) {
                    Some(i) => {
                        let w = g.wires.remove(i);
                        changed = true;
                        // (a field shown as a socket goes back to a field if the wire is not put back)
                        if g.node(id)
                            .is_some_and(|n| crate::editor::values::sockets(&n.kind).contains(&name))
                        {
                            g.take_value(w.from.0, id, &name);
                            self.unplugged = Some((id, name.clone()));
                        }
                        Drag::Wire {
                            from: w.from,
                            port,
                            via: w.via,
                            snap: None,
                        }
                    }
                    // an empty input: a wire drawn back from it, to an output
                    None => Drag::WireBack {
                        to: (id, name),
                        port,
                        snap: None,
                    },
                },
                Hit::Node(id) | Hit::Collapse(id) => {
                    self.item = None;
                    if !self.selected.contains(&id) {
                        if !shift {
                            self.selected.clear();
                        }
                        self.selected.insert(id);
                    }
                    Drag::Move
                }
                Hit::NodeSize(id, corner) => {
                    self.item = None;
                    if !self.selected.contains(&id) {
                        self.selected.clear();
                        self.selected.insert(id);
                    }
                    if g.node(id).is_some_and(|n| n.locked) {
                        Drag::None
                    } else {
                        Drag::NodeSize(id, corner)
                    }
                }
                Hit::Reroute(id) if shift => match extras::dot_source(g, cat, id) {
                    Some((from, port, via)) => {
                        let port = g
                            .node(from.0)
                            .and_then(|n| self.out_port(n, cat, from.1 as usize))
                            .unwrap_or(port);
                        Drag::Wire {
                            from,
                            port,
                            via,
                            snap: None,
                        }
                    }
                    None => Drag::None,
                },
                Hit::Reroute(id) => {
                    self.pick(Item::Reroute(id));
                    Drag::Reroute(id)
                }
                Hit::Group(id, part) => {
                    self.pick(Item::Group(id));
                    if g.groups.iter().any(|gr| gr.id == id && gr.locked) {
                        Drag::None
                    } else if let Part::Size(c) = part {
                        Drag::GroupSize(id, c)
                    } else {
                        self.group_drag(g, cat, id)
                    }
                }
                Hit::Note(id, Part::Size(c)) => {
                    self.pick(Item::Note(id));
                    Drag::NoteSize(id, c)
                }
                Hit::Note(id, _) => {
                    self.pick(Item::Note(id));
                    Drag::Note(id)
                }
                Hit::Empty => {
                    if !shift {
                        self.selected.clear();
                    }
                    self.item = None;
                    Drag::Box(origin)
                }
            }
        };
        self.drag_from = self.held(g, cat);
        changed
    }

    /// Where what the drag holds starts: the selected nodes' places (those not locked), or the rectangle of the
    /// node, group or note it moves or resizes.
    pub(super) fn held(&self, g: &EGraph, cat: &Catalog) -> DragFrom {
        let mut f = DragFrom::default();
        match &self.drag {
            Drag::Move => {
                f.nodes = g
                    .nodes
                    .iter()
                    .filter(|n| self.selected.contains(&n.id) && !n.locked)
                    .map(|n| (n.id, n.pos))
                    .collect();
            }
            Drag::NodeSize(id, _) => {
                f.rect = g.nodes.iter().find(|n| n.id == *id).map(|n| {
                    let l = self.lay(n, n.spec(cat));
                    Rect::from_min_size(n.pos, n.size.unwrap_or(vec2(l.width, l.height)))
                });
            }
            Drag::Group { id, .. } | Drag::GroupSize(id, _) => {
                f.rect = g.groups.iter().find(|gr| gr.id == *id).map(|gr| gr.rect);
            }
            Drag::Note(id) | Drag::NoteSize(id, _) => {
                f.rect = g.notes.iter().find(|n| n.id == *id).map(|n| n.rect);
            }
            _ => {}
        }
        f
    }

    /// A drag goes on: what it holds moves or is resized; answers whether the graph changed.
    pub(super) fn drag_on(
        &mut self,
        d: Vec2,
        rect: Rect,
        g: &mut EGraph,
        cat: &Catalog,
        sh: &Shared,
        pointer: Option<Pos2>,
    ) -> bool {
        let mut changed = false;

        let dw = d / self.zoom;
        let moved = d != Vec2::ZERO;
        // where the pointer has taken what is held, and that on the grid when snapping
        self.drag_from.gone += dw;
        let gone = self.drag_from.gone;
        let step = sh.prefs.grid;
        let place = |p: Pos2| if sh.prefs.snap { on_grid(p, step) } else { p };
        let edge = |p: Pos2| if sh.prefs.snap_size { on_grid(p, step) } else { p };
        if let (Drag::Minimap, Some(p)) = (&self.drag, pointer) {
            self.minimap_go(rect, p);
        }
        if let Drag::NodeSize(id, c) = self.drag {
            if let (Some(n), Some(r0)) = (g.nodes.iter_mut().find(|n| n.id == id), self.drag_from.rect) {
                let t = n.spec(cat);
                // the corner's edges where the pointer took them (on the grid when snapping), the opposite ones kept
                let r = c.resize(r0, gone, vec2(MIN_W, HEADER_H), edge);
                n.size = Some(r.size());
                // kept at what it lays out to (never smaller than its rows), still against the kept edges
                let l = self.lay(n, t);
                n.size = Some(vec2(l.width, l.height));
                n.pos = pos2(
                    if c.left() { r0.max.x - l.width } else { r0.min.x },
                    if c.top() { r0.max.y - l.height } else { r0.min.y },
                );
            }
            changed |= moved;
        }
        match &self.drag {
            Drag::Pan => self.pan += d,
            Drag::Move => {
                for n in g.nodes.iter_mut() {
                    if let Some(p0) = self.drag_from.nodes.get(&n.id) {
                        n.pos = place(*p0 + gone);
                    }
                }
                changed |= moved;
            }
            Drag::Reroute(id) => {
                if let Some(r) = g.reroutes.iter_mut().find(|r| r.id == *id) {
                    r.pos += dw;
                }
                changed |= moved;
            }
            Drag::Group {
                id,
                nodes,
                notes,
                dots,
                groups,
            } => {
                // the group's corner where the pointer took it (on the grid when snapping), all it holds with it
                let Some(r0) = self.drag_from.rect else { return changed };
                let Some(now) = g.groups.iter().find(|gr| gr.id == *id).map(|gr| gr.rect.min) else {
                    return changed;
                };
                let dw = place(r0.min + gone) - now;
                for n in g.nodes.iter_mut().filter(|n| nodes.contains(&n.id)) {
                    n.pos += dw;
                }
                for n in g.notes.iter_mut().filter(|n| notes.contains(&n.id)) {
                    n.rect = n.rect.translate(dw);
                }
                for r in g.reroutes.iter_mut().filter(|r| dots.contains(&r.id)) {
                    r.pos += dw;
                }
                for gr in g.groups.iter_mut().filter(|gr| gr.id == *id || groups.contains(&gr.id)) {
                    gr.rect = gr.rect.translate(dw);
                }
                changed |= moved;
            }
            Drag::GroupSize(id, c) => {
                if let (Some(gr), Some(r0)) = (g.groups.iter_mut().find(|gr| gr.id == *id), self.drag_from.rect) {
                    gr.rect = c.resize(r0, gone, vec2(160.0, 90.0), edge);
                }
                changed |= moved;
            }
            Drag::Note(id) => {
                if let (Some(n), Some(r0)) = (g.notes.iter_mut().find(|n| n.id == *id), self.drag_from.rect) {
                    n.rect = n.rect.translate(place(r0.min + gone) - n.rect.min);
                }
                changed |= moved;
            }
            Drag::NoteSize(id, c) => {
                if let (Some(n), Some(r0)) = (g.notes.iter_mut().find(|n| n.id == *id), self.drag_from.rect) {
                    n.rect = c.resize(r0, gone, vec2(120.0, 60.0), edge);
                }
                changed |= moved;
            }
            _ => {}
        }
        changed
    }

    /// A drag ends: a wire dropped on an input, on a node or on nothing (the search box), moved nodes snapped, the
    /// box's nodes selected; answers whether the graph changed.
    pub(super) fn drag_end(
        &mut self,
        rect: Rect,
        g: &mut EGraph,
        cat: &Catalog,
        sh: &Shared,
        pointer: Option<Pos2>,
    ) -> bool {
        let mut changed = false;
        match std::mem::replace(&mut self.drag, Drag::None) {
            // (the snap was found this frame, for the pointer where it was let go; not snapped, nothing changes)
            Drag::WireBack {
                to,
                snap: Some(End::Out(id, slot)),
                ..
            } => {
                g.connect_via((id, slot), to, vec![]);
                changed = true;
            }
            Drag::Fan {
                from,
                tos,
                snap: Some(End::Out(id, slot)),
            } if from != (id, slot) => {
                for w in g
                    .wires
                    .iter_mut()
                    .filter(|w| w.from == from && tos.iter().any(|t| t.0 == w.to))
                {
                    w.from = (id, slot);
                }
                changed = true;
            }
            Drag::Wire { from, port, via, snap } => {
                // snapped onto an input: connected there, wherever the pointer is
                if let Some(End::In(id, name)) = snap {
                    g.connect_via(from, (id, name), via);
                    changed = true;
                } else if let Some(p) = pointer {
                    match self.hit(rect, g, cat, p) {
                        Hit::In(id, name, p2) if sh.fits(port, p2) && id != from.0 => {
                            g.connect_via(from, (id, name), via);
                            changed = true;
                        }
                        Hit::Node(id) if id != from.0 => {
                            // onto a node: its first input of that port, free ones first
                            if let Some(t) = g.node(id).and_then(|n| n.spec(cat)) {
                                let names: Vec<String> = t
                                    .inputs
                                    .iter()
                                    .filter(|i| wire_port(&i.kind).is_some_and(|p| sh.fits(port, p)))
                                    .map(|i| i.name.clone())
                                    .collect();
                                let free = names
                                    .iter()
                                    .find(|n| !g.wires.iter().any(|w| w.to == (id, (*n).clone())));
                                if let Some(name) = free.or(names.first()) {
                                    g.connect_via(from, (id, name.clone()), via);
                                    changed = true;
                                }
                            }
                        }
                        Hit::Empty => {
                            self.search = Some(Search {
                                at: self.world(rect, p),
                                screen: p,
                                text: String::new(),
                                from: Some((from, port)),
                                via,
                                first: true,
                            });
                        }
                        _ => {}
                    }
                }
                // (dots a picked-up wire left behind go, unless the search may still use them)
                if self.search.as_ref().is_none_or(|s| s.via.is_empty()) {
                    let before = g.reroutes.len();
                    g.prune_reroutes();
                    changed |= g.reroutes.len() != before;
                }
            }
            Drag::Box(start) => {
                if let Some(p) = pointer {
                    let b = Rect::from_two_pos(start, p);
                    for (id, (nr, ..)) in self.rects(rect, g, cat) {
                        if b.intersects(nr) {
                            self.selected.insert(id);
                        }
                    }
                }
            }
            _ => {}
        }
        // a field's wire taken out and not put back: a field again
        if let Some((id, name)) = self.unplugged.take()
            && !g.wires.iter().any(|w| w.to.0 == id && w.to.1 == name)
        {
            g.set_socket(id, &name, false);
            changed = true;
        }
        changed
    }

    /// A click at `p` (not in the minimap): selects what is there, or nothing.
    pub(super) fn click(&mut self, rect: Rect, g: &mut EGraph, cat: &Catalog, p: Pos2, shift: bool) -> bool {
        self.search = None;
        match self.hit(rect, g, cat, p) {
            // the chevron: the node collapsed or opened, the selection with it when the node is in it (as Alt+C),
            // the selection otherwise left as it is
            Hit::Collapse(id) => {
                if self.selected.contains(&id) && self.selected.len() > 1 {
                    return self.toggle_collapse(g);
                }
                if let Some(n) = g.node_mut(id) {
                    n.collapsed = !n.collapsed;
                    return true;
                }
            }
            Hit::Node(id) | Hit::NodeSize(id, _) | Hit::Out(id, ..) | Hit::In(id, ..) => {
                self.item = None;
                if !shift {
                    self.selected.clear();
                }
                self.selected.insert(id);
            }
            Hit::Reroute(id) => self.pick(Item::Reroute(id)),
            Hit::Group(id, _) => self.pick(Item::Group(id)),
            Hit::Note(id, _) => self.pick(Item::Note(id)),
            Hit::Empty => {
                self.selected.clear();
                self.item = None;
            }
        }
        false
    }

    /// A double-click at `p` (not in the minimap): a dot on a wire, the search box, a dot removed, a node back to its
    /// size, a group or node renamed, a value node for a field's socket; answers whether the graph changed.
    pub(super) fn double_click(&mut self, rect: Rect, g: &mut EGraph, cat: &Catalog, sh: &mut Shared, p: Pos2) -> bool {
        let mut changed = false;
        match self.hit(rect, g, cat, p) {
            Hit::Empty => match self.wire_at(rect, g, cat, p, sh) {
                // on a wire: a dot there
                Some((w, seg)) => {
                    let id = g.next_reroute_id();
                    g.reroutes.push(crate::editor::Reroute {
                        id,
                        pos: self.world(rect, p),
                    });
                    g.wires[w].via.insert(seg, id);
                    self.pick(Item::Reroute(id));
                    changed = true;
                }
                None => {
                    self.search = Some(Search {
                        at: self.world(rect, p),
                        screen: p,
                        text: String::new(),
                        from: None,
                        via: vec![],
                        first: true,
                    });
                }
            },
            Hit::Reroute(id) => {
                g.remove_reroute(id);
                self.item = None;
                changed = true;
            }
            // the corner, double-clicked: back to its type's size
            Hit::NodeSize(id, _) => {
                if let Some(n) = g.node_mut(id) {
                    changed |= n.size.take().is_some();
                }
            }
            Hit::Group(id, Part::Title) => self.rename = Some((id, true)),
            // a field's socket (shown as one, or shown under the pointer), with nothing wired in: a value node for it
            Hit::In(id, name, _) => {
                let socket = g.node(id).is_some_and(|n| {
                    !crate::editor::values::is_value(&n.kind)
                        && (n.lits.contains_key(&name) || crate::editor::values::sockets(&n.kind).contains(&name))
                });
                if socket && !g.wires.iter().any(|w| w.to == (id, name.clone())) {
                    self.make_value = Some((id, name));
                }
            }
            // the header: its name, edited in place; its picture: the image viewer
            Hit::Node(id) => {
                if let Some(n) = g.node(id) {
                    let lay = self.lay(n, n.spec(cat));
                    let nr = self.node_rect(rect, n.pos, &lay);
                    if p.y < nr.top() + HEADER_H * self.zoom {
                        self.rename_node = Some((id, true));
                    } else if !n.collapsed
                        && self.views.get(&id).is_some_and(|v| v.view)
                        && self
                            .pictures
                            .get(&id)
                            .is_some_and(|pic| super::node::picture_rect(nr, &lay, self.zoom, pic).contains(p))
                    {
                        sh.view = Some(id);
                    }
                }
            }
            _ => {}
        }
        changed
    }

    /// A right-click at `p` (not in the minimap): the search box on nothing, else selects what is there.
    pub(super) fn secondary_click(&mut self, rect: Rect, g: &EGraph, cat: &Catalog, p: Pos2) {
        self.search = None;
        // (no menus: a right-click selects; the selection toolbar, Delete and double-clicks do the rest)
        match self.hit(rect, g, cat, p) {
            Hit::Empty => {
                self.search = Some(Search {
                    at: self.world(rect, p),
                    screen: p,
                    text: String::new(),
                    from: None,
                    via: vec![],
                    first: true,
                });
            }
            Hit::Node(id) | Hit::Collapse(id) | Hit::NodeSize(id, _) | Hit::Out(id, ..) | Hit::In(id, ..) => {
                if !self.selected.contains(&id) {
                    self.selected.clear();
                    self.selected.insert(id);
                }
                self.item = None;
            }
            Hit::Reroute(id) => self.pick(Item::Reroute(id)),
            Hit::Group(id, _) => self.pick(Item::Group(id)),
            Hit::Note(id, _) => self.pick(Item::Note(id)),
        }
    }

    /// The keys, when no text field has the keyboard: delete, fit, zoom, and the shortcuts; answers whether the graph
    /// changed.
    pub(super) fn keys(&mut self, ui: &egui::Ui, rect: Rect, g: &mut EGraph, cat: &Catalog) -> bool {
        let mut changed = false;
        use crate::keys::{Action, pressed};
        let (del, fit, zin, zout, zreset) = ui.input_mut(|i| {
            (
                pressed(i, Action::Delete),
                pressed(i, Action::Fit),
                pressed(i, Action::ZoomIn),
                pressed(i, Action::ZoomOut),
                pressed(i, Action::ZoomReset),
            )
        });
        for (on, c) in [
            (zin, Command::ZoomIn),
            (zout, Command::ZoomOut),
            (zreset, Command::ZoomReset),
        ] {
            if on {
                self.command(g, cat, c);
            }
        }
        if del && !self.selected.is_empty() {
            changed |= self.delete_selected(g);
        } else if del && self.item.is_some() {
            changed |= self.remove_item(g);
        }
        if fit {
            self.fit(rect, g, cat);
        }
        changed |= self.shortcuts(ui, g, cat);
        changed
    }
}
