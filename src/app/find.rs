//! Find a node (Ctrl+F, Edit: "Find a node…"): a box under the run bar listing the workflow's nodes by name (a name
//! given, or the type's title), filtered as you type. Up and Down move, Enter or a click selects the node and centres
//! the view on it; Esc or a click away closes the box.

use egui::{Key, RichText, Sense, vec2};

use super::App;
use crate::theme;

/// The box's state, kept in egui's memory: whether it is open, the text, the row picked, and whether the field
/// still has to take the keyboard.
#[derive(Clone, Default)]
struct Find {
    open: bool,
    text: String,
    pick: usize,
    focus: bool,
}

const WIDTH: f32 = 340.0;
/// The most rows shown.
const ROWS: usize = 10;

fn id() -> egui::Id {
    egui::Id::new("find a node")
}

impl App {
    /// Whether the box is open.
    pub(super) fn find_open(ctx: &egui::Context) -> bool {
        ctx.data(|d| d.get_temp::<Find>(id()).is_some_and(|f| f.open))
    }

    /// Opens the box (from the menu).
    pub(super) fn open_find(ctx: &egui::Context) {
        ctx.data_mut(|d| {
            *d.get_temp_mut_or_default::<Find>(id()) = Find {
                open: true,
                focus: true,
                ..Default::default()
            }
        });
    }

    /// The box, when open; Ctrl+F opens it (or closes it).
    pub(super) fn find_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut f: Find = ctx.data(|d| d.get_temp(id())).unwrap_or_default();
        if ctx.input_mut(|i| crate::keys::pressed(i, crate::keys::Action::Find)) {
            f = if f.open {
                Find::default()
            } else {
                Find {
                    open: true,
                    focus: true,
                    ..Default::default()
                }
            };
        }
        if !f.open || self.tab().graph.nodes.is_empty() {
            ctx.data_mut(|d| d.insert_temp(id(), Find::default()));
            return;
        }
        // the nodes whose name, type title or kind holds the text, in reading order (top to bottom, then left)
        let q = f.text.trim().to_lowercase();
        let mut found: Vec<(u32, String, Option<String>, egui::Pos2)> = self
            .tab()
            .graph
            .nodes
            .iter()
            .filter_map(|n| {
                let t = n.spec(&self.cat);
                let name = n.title(t).to_string();
                let kind = t.map_or(n.kind.clone(), |t| t.title().to_string());
                let hit = q.is_empty()
                    || name.to_lowercase().contains(&q)
                    || kind.to_lowercase().contains(&q)
                    || n.kind.to_lowercase().contains(&q);
                hit.then(|| (n.id, name.clone(), n.title.is_some().then_some(kind), n.pos))
            })
            .collect();
        found.sort_by(|a, b| {
            (a.3.y, a.3.x)
                .partial_cmp(&(b.3.y, b.3.x))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let (up, down, enter, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });
        if down {
            f.pick = (f.pick + 1).min(found.len().saturating_sub(1));
        }
        if up {
            f.pick = f.pick.saturating_sub(1);
        }
        f.pick = f.pick.min(found.len().saturating_sub(1));

        let canvas = ui.max_rect();
        let at = egui::pos2(canvas.center().x - WIDTH / 2.0, canvas.top() + 56.0);
        let mut chosen: Option<u32> = None;
        let mut close = esc;
        let area = egui::Area::new(id())
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(6.0).show(ui, |ui| {
                    ui.set_width(WIDTH - 12.0);
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut f.text)
                            .margin(crate::theme::FIELD_MARGIN)
                            .hint_text("Find a node")
                            .desired_width(f32::INFINITY),
                    );
                    if f.focus {
                        field.request_focus();
                        f.focus = false;
                    }
                    if field.changed() {
                        f.pick = 0;
                    }
                    if enter {
                        chosen = found.get(f.pick).map(|r| r.0);
                    }
                    ui.add_space(4.0);
                    if found.is_empty() {
                        ui.label(RichText::new("No node by that name.").color(theme::faint()).size(12.0));
                    }
                    for (k, (nid, name, kind, _)) in found.iter().take(ROWS).enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
                        if k == f.pick {
                            ui.painter().rect_filled(r, 4.0, theme::raised_hi());
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 4.0, theme::raised());
                        }
                        let p = ui.painter();
                        let name_at = r.left_center() + vec2(8.0, 0.0);
                        let nr = p.text(
                            name_at,
                            egui::Align2::LEFT_CENTER,
                            name,
                            egui::FontId::proportional(12.5),
                            theme::text(),
                        );
                        if let Some(kind) = kind {
                            p.text(
                                nr.right_center() + vec2(8.0, 0.0),
                                egui::Align2::LEFT_CENTER,
                                kind,
                                egui::FontId::proportional(11.5),
                                theme::faint(),
                            );
                        }
                        p.text(
                            r.right_center() - vec2(8.0, 0.0),
                            egui::Align2::RIGHT_CENTER,
                            format!("#{nid}"),
                            theme::mono(11.0),
                            theme::faint(),
                        );
                        if resp.clicked() {
                            chosen = Some(*nid);
                        }
                    }
                    if found.len() > ROWS {
                        ui.label(
                            RichText::new(format!("{} more: type to narrow", found.len() - ROWS))
                                .color(theme::faint())
                                .size(11.5),
                        );
                    }
                });
            });
        // a click elsewhere closes it
        if ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer() {
            close = true;
        }
        if let Some(nid) = chosen {
            let t = &mut self.tabs[self.cur];
            t.canvas.show_node(&t.graph, &self.cat, nid);
            close = true;
        }
        ctx.data_mut(|d| d.insert_temp(id(), if close { Find::default() } else { f }));
    }
}
