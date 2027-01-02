//! The canvas: zoom, pointer and painting.

use egui::{Color32, Context, Pos2, Rect, Sense, Stroke, Ui, vec2};
use ketcher_core::edit::Selection;
use ketcher_core::editor::{Pointer, Tool};
use ketcher_core::geom::Vec2;
use ketcher_core::scene::{Item, Scene};

use super::Ketcher;
use crate::canvas::{self, Highlights, View};
use crate::theme::{self, icon_button};

const ZOOMS: [f32; 21] = [
    0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.7, 2.0, 2.5, 3.0, 3.5,
    4.0, 5.0,
];

const SNAP_LINE: Color32 = Color32::from_rgb(0x36, 0x5c, 0xff);

impl Ketcher {
    pub fn canvas_width(&self) -> f32 {
        self.canvas.width()
    }

    pub fn view(&self) -> View {
        View { scale: self.zoom, origin: self.canvas.min + self.offset }
    }

    /// Where a point of the document is on the screen.
    pub fn to_screen(&self, p: Vec2) -> Pos2 {
        self.view().pos(p * self.settings.bond_length)
    }

    fn to_doc(&self, p: Pos2) -> Vec2 {
        self.view().back(p) * (1.0 / self.settings.bond_length)
    }

    pub(super) fn zoom_to(&mut self, zoom: f32, around: Pos2) {
        let zoom = zoom.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
        let from = around - self.canvas.min;
        self.offset = from - (from - self.offset) * (zoom / self.zoom);
        self.zoom = zoom;
    }

    pub(super) fn step_zoom(&mut self, by: i32) {
        let next = if by > 0 {
            ZOOMS.iter().find(|z| **z > self.zoom + 0.01)
        } else {
            ZOOMS.iter().rev().find(|z| **z < self.zoom - 0.01)
        };
        if let Some(z) = next {
            self.zoom_to(*z, self.canvas.center());
        }
    }

    /// Bring everything into view.
    pub(super) fn center(&mut self) {
        let Some(b) = self.editor.scene.bounds() else {
            self.offset = self.canvas.size() / 2.0;
            return;
        };
        let into = Rect::from_min_size(Pos2::ZERO, self.canvas.size()).shrink(30.0);
        let v = View::fit(b, into, self.zoom.max(1.0));
        (self.zoom, self.offset) = (v.scale.max(ZOOMS[0]), v.origin.to_vec2());
    }

    pub(super) fn canvas_ui(&mut self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Canvas"));
        if rect.size() != self.canvas.size() && self.canvas.is_positive() {
            // Keep the middle in the middle.
            self.offset += (rect.size() - self.canvas.size()) / 2.0;
        }
        self.canvas = rect;
        if self.center_soon && !self.editor.is_dragging() {
            self.center();
            self.center_soon = false;
        }
        if self.dialog.is_none() {
            self.pointer_input(ui, &response);
        }
        response.context_menu(|ui| self.context_menu(ui));
        self.paint(ui, rect);
        self.selection_tools(ui.ctx(), rect);
    }

    /// Small buttons above what is selected.
    fn selection_tools(&mut self, ctx: &Context, canvas: Rect) {
        if self.dialog.is_some() || self.leaving || self.editor.is_dragging() {
            return;
        }
        let Some((_, grip)) = self.editor.rotation_handle() else { return };
        let at = self.to_screen(grip) - vec2(50.0, 54.0);
        let room = Rect::from_min_max(canvas.min, canvas.max - vec2(100.0, 28.0));
        let area = egui::Area::new("selection-tools".into()).order(egui::Order::Middle);
        area.fixed_pos(room.clamp(at)).constrain(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (id, name) in [
                    ("transform-flip-h", "Flip horizontally"),
                    ("transform-flip-v", "Flip vertically"),
                    ("delete", "Delete selection"),
                ] {
                    let frame = theme::group(egui::Margin::ZERO);
                    if frame.show(ui, |ui| icon_button(ui, id, name, false)).inner.clicked() {
                        self.run(ctx, id);
                    }
                }
            });
        });
    }

    fn pointer_input(&mut self, ui: &Ui, response: &egui::Response) {
        let (modifiers, scroll, zoom) =
            ui.input(|i| (i.modifiers, i.smooth_scroll_delta(), i.zoom_delta()));
        let Some(at) = ui.input(|i| i.pointer.latest_pos()) else {
            self.editor.leave();
            return;
        };
        let over = response.contains_pointer();
        if over && zoom != 1.0 {
            self.zoom_to(self.zoom * zoom, at);
        } else if over {
            self.offset += scroll;
        }
        let p = Pointer {
            at: self.to_doc(at),
            shift: modifiers.shift,
            ctrl: modifiers.command,
            alt: modifiers.alt,
        };
        self.pointer = p;
        let (pressed, down, released, middle, moved) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.primary_pressed(),
                p.primary_down(),
                p.primary_released(),
                p.middle_down(),
                p.delta(),
            )
        });
        // Letters on whole pixels are sharp, but would jump while bonds glide.
        let glides = over && (down || middle || zoom != 1.0 || scroll != egui::Vec2::ZERO);
        let snaps = ui.ctx().tessellation_options(|o| o.round_text_to_pixels);
        if snaps == glides {
            ui.ctx().tessellation_options_mut(|o| o.round_text_to_pixels = !glides);
            ui.ctx().request_repaint();
        }
        let hand = matches!(self.editor.tool, Tool::Hand);
        if hand && down && response.is_pointer_button_down_on() || middle && over {
            self.offset += moved;
            return;
        }
        if hand {
            return;
        }
        if response.secondary_clicked() {
            let item = self.editor.pick(p.at, &|i| i != Item::Decoration);
            self.context = item.map(|i| self.editor.group_at(i, p.at));
            self.context_at = p.at;
        }
        if pressed && over {
            self.editor.press(&p);
            if self.is_sequence() {
                self.caret_to(at);
            }
        }
        // A quick click can come and go within one frame.
        if released {
            let pasted = matches!(self.editor.tool, Tool::Paste(_)) && over;
            self.editor.release(&p);
            if response.double_clicked() {
                self.editor.double_click(&p);
            }
            if pasted && self.settings.reset_to_select < 2
                || over && self.settings.reset_to_select == 0
            {
                let kept = std::mem::take(&mut self.editor.selection);
                self.run(ui.ctx(), "select-rectangle");
                self.editor.selection = kept;
            }
        } else if pressed {
            // Dragging starts with the next frame.
        } else if down {
            self.editor.drag(&p, 1.0 / (f64::from(self.zoom) * self.settings.bond_length));
        } else if over {
            self.editor.hover(&p);
            self.preview_soon(ui.ctx(), &p);
        } else {
            self.editor.leave();
        }
        ui.ctx().set_cursor_icon(match self.editor.tool {
            _ if !over => egui::CursorIcon::Default,
            Tool::Select(_) | Tool::SGroup(_) if self.editor.is_on_bracket() && down => {
                egui::CursorIcon::Grabbing
            }
            Tool::Select(_) | Tool::SGroup(_) if self.editor.is_on_bracket() => {
                egui::CursorIcon::Grab
            }
            Tool::Select(_) if self.editor.hover.is_some() => egui::CursorIcon::PointingHand,
            Tool::Select(_) => egui::CursorIcon::Default,
            Tool::Turn if down => egui::CursorIcon::Grabbing,
            Tool::Turn => egui::CursorIcon::Grab,
            Tool::Text => egui::CursorIcon::Text,
            _ => egui::CursorIcon::Crosshair,
        });
    }

    /// Resting on an atom or bond shows what a click would make of it.
    fn preview_soon(&mut self, ctx: &Context, p: &Pointer) {
        const DELAY: f64 = 0.3;
        let (now, target) = (ctx.input(|i| i.time), self.editor.target());
        if self.resting.0 != target {
            self.resting = (target, now);
        }
        if target.is_none() || self.editor.preview.is_some() {
            return;
        }
        let left = self.resting.1 + DELAY - now;
        if left <= 0.0 {
            self.editor.show_preview(p);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
    }

    fn paint(&mut self, ui: &Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::CANVAS);
        let view = self.view();
        let lit = std::mem::take(&mut self.lit);
        if !lit.is_empty() {
            // It goes out again when the pointer leaves the entry.
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let e = &self.editor;
        let lights = Highlights { doc: &e.doc, scene: &e.scene, options: &e.options };
        if self.is_sequence() {
            self.paint_sequence(ui, &painter, &lit);
            let e = &self.editor;
            canvas::paint(&painter, &view, &e.scene, &e.doc, &mut self.pictures, 1.0);
            return;
        }
        for (item, color) in &e.doc.highlights {
            let fill = canvas::color(*color);
            lights.paint(&painter, &view, &Selection::from([*item]), fill, Stroke::NONE);
        }
        lights.paint(&painter, &view, &e.selection, canvas::SELECTED, Stroke::NONE);
        // What the entry under the pointer in a menu is about.
        let line = Stroke::new(1.2, canvas::HOVER_LINE);
        lights.paint(&painter, &view, &lit, canvas::HOVERED, line);
        // Brackets do not show by themselves what is in them, such as ions.
        if let Some(Item::SGroup(id)) = e.hover
            && let Some(g) = e.doc.sgroups.get(id).filter(|g| !g.is_contracted())
        {
            let inside = e.doc.selection_of(&g.atoms.iter().copied().collect());
            lights.paint(&painter, &view, &inside, canvas::HOVERED, Stroke::NONE);
        }
        if let Some(item) = e.hover {
            let on = e.selection.contains(&item);
            let fill = if on { canvas::HOVERED } else { Color32::TRANSPARENT };
            let line = Stroke::new(1.2, canvas::HOVER_LINE);
            lights.paint(&painter, &view, &Selection::from([item]), fill, line);
        }
        // The bond of a side chain under the pointer is told from the others by
        // their fading.
        let side = |id| e.scene.routes.get(&id).is_some_and(|r| r.is_side);
        let traced = match e.hover {
            Some(Item::Link(id)) if e.options.snake && side(id) => Some(id),
            _ => None,
        };
        let color = |item| match item {
            Item::Link(id) if traced == Some(id) => Some([0x23, 0x74, 0xb5]),
            Item::Link(id) if traced.is_some() && side(id) => {
                let is_hydrogen = e.doc.links.get(id).is_some_and(|l| l.is_hydrogen());
                Some(if is_hydrogen { [0xd3, 0xd3, 0xd3] } else { [0xbf, 0xde, 0xf2] })
            }
            _ => None,
        };
        let (scene, doc) = e.preview.as_ref().map_or((&e.scene, &e.doc), |v| (&v.scene, &v.doc));
        canvas::paint_as(&painter, &view, scene, doc, &mut self.pictures, 1.0, &color);
        lights.markers(&painter, &view, &e.selection, e.hover);
        // What would be joined on letting go.
        let targets = e.merge.atoms.values().map(|to| Item::Atom(*to));
        let targets = targets.chain(e.merge.bonds.values().map(|to| Item::Bond(*to)));
        let line = Stroke::new(1.5, SNAP_LINE);
        lights.paint(&painter, &view, &targets.collect(), Color32::TRANSPARENT, line);

        let scale = self.settings.bond_length;
        let pos = |p: Vec2| view.pos(p * scale);
        let accent = Stroke::new(1.2, canvas::HOVER_LINE);
        let single = (e.selection.len() == 1).then(|| e.selection.first().copied()).flatten();
        for item in [single, e.hover].into_iter().flatten() {
            for (_, at) in e.handles(item) {
                painter.circle(pos(at), 4.0, Color32::WHITE, accent);
            }
        }
        if let Some((center, grip)) = e.rotation_handle()
            && let Some(bounds) = e.selection_box()
        {
            let (c, g) = (pos(center), pos(grip));
            let line = Stroke::new(1.0, theme::FRAME);
            let frame = Rect::from_min_max(pos(bounds.min), pos(bounds.max));
            let frame = frame.expand(0.575 * scale as f32 * self.zoom);
            let mut outline = Vec::new();
            egui::epaint::tessellator::path::rounded_rectangle(&mut outline, frame, 20.0.into());
            outline.push(outline[0]);
            painter.extend(egui::Shape::dashed_line(&outline, line, 3.0, 1.5));
            let link = [g, Pos2::new(g.x, frame.top())];
            painter.extend(egui::Shape::dashed_line(&link, line, 3.0, 1.5));
            painter.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], line);
            painter.line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)], line);
            let over = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| p.distance(g) < 11.0);
            let fill = if over { SNAP_LINE } else { theme::FRAME };
            painter.circle_filled(g, 10.0, fill);
            // Two arrows that go around.
            let white = Stroke::new(1.4, Color32::WHITE);
            for turn in [0.0, std::f32::consts::PI] {
                let at = |a: f32, r: f32| g + egui::Vec2::angled(turn + a) * r;
                let arc = (0..=8).map(|i| at(0.3 + i as f32 * 0.25, 5.2)).collect();
                painter.line(arc, white);
                let head = vec![at(2.95, 5.4), at(2.2, 7.6), at(2.2, 2.8)];
                painter.add(egui::Shape::convex_polygon(head, Color32::WHITE, Stroke::NONE));
            }
        }
        if e.marquee.len() > 1 {
            let points: Vec<Pos2> = e.marquee.iter().map(|p| pos(*p)).collect();
            let mut outline = points;
            outline.push(outline[0]);
            painter.extend(egui::Shape::dashed_line(
                &outline,
                Stroke::new(1.0, Color32::GRAY),
                4.0,
                3.0,
            ));
        }
        if let Some([a, b]) = e.link {
            painter.line_segment([pos(a), pos(b)], line);
        }
        if let Some(ghost) = &e.ghost {
            if self.ghost.as_ref().is_none_or(|(s, _)| s != ghost) {
                self.ghost = Some((ghost.clone(), Scene::new(ghost, &e.options)));
            }
        } else {
            self.ghost = None;
        }
        if let Some((s, scene)) = &self.ghost {
            canvas::paint(&painter, &view, scene, s, &mut self.pictures, 0.6);
        }
        if !e.info.is_empty() {
            let at = pos(self.pointer.at) + vec2(14.0, -14.0);
            let font = egui::FontId::proportional(13.0);
            let galley = painter.layout_no_wrap(e.info.clone(), font, Color32::BLACK);
            let back = Rect::from_min_size(at, galley.size()).expand(4.0);
            painter.rect_filled(back, 3.0, Color32::from_white_alpha(230));
            painter.galley(at, galley, Color32::BLACK);
        }
        if e.doc.is_empty() && e.ghost.is_none() && self.dialog.is_none() {
            let text = "Choose a tool on the left, or open or paste a structure";
            let font = egui::FontId::proportional(15.0);
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, font, Color32::GRAY);
        }
    }
}
