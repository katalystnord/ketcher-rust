//! The ruler above the snake and sequence layouts, which says how many
//! monomers go in a row. Sizes are Ketcher's, for a scale of 40 pixels.

use egui::{Align2, Color32, FontId, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use ketcher_core::geom::v2;

use crate::app::Ketcher;
use crate::theme;

const HEIGHT: f32 = 28.0;
/// Where the first row starts, and how wide a monomer is.
const SNAKE: (f64, f64) = (25.0, 60.0);
/// The same for ten letters and the gap after them.
const TENS: (f64, f64) = (40.0, 210.0);
const EVERY: usize = 10;
/// More would only make the document unwieldy.
const MOST: usize = 1000;

/// Rows of letters are a whole number of tens.
pub fn whole_line(count: usize) -> usize {
    ((count.min(MOST) + EVERY / 2) / EVERY).max(1) * EVERY
}

impl Ketcher {
    fn row_length(&self) -> usize {
        if self.is_sequence() { self.panel.rows[1] } else { self.per_row() }
    }

    pub fn set_row_length(&mut self, count: usize) {
        if self.is_sequence() {
            self.panel.rows[1] = whole_line(count);
            self.editor.options.line = self.panel.rows[1];
            self.editor.refresh();
            self.lay_out_letters_again();
        } else {
            self.panel.rows[0] = count.clamp(1, MOST);
            let rows = self.per_row();
            if !self.editor.doc.monomers.is_empty() {
                self.editor.edit(|s| s.arrange_in_rows(rows));
            }
        }
    }

    /// Where the end of a row of so many is on the screen.
    fn row_end(&self, count: usize) -> f32 {
        let (start, step, n) = self.marks(count);
        self.to_screen(v2((start + n * step) / 40.0, 0.0)).x
    }

    fn marks(&self, count: usize) -> (f64, f64, f64) {
        if self.is_sequence() {
            (TENS.0, TENS.1, (count / EVERY) as f64)
        } else {
            (SNAKE.0, SNAKE.1, count as f64)
        }
    }

    pub(crate) fn ruler(&mut self, ui: &mut Ui) {
        if !self.is_snake() {
            return;
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::WHITE);
        painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::LINE));

        // The marks: numbers between monomers, and lines between tens.
        let is_sequence = self.is_sequence();
        let each = if is_sequence { EVERY } else { 1 };
        let step = (self.row_end(each) - self.row_end(0)).max(1.0);
        let is_far = self.zoom <= 0.5;
        let first = ((rect.left() - self.row_end(0)) / step).floor().max(0.0) as usize;
        let count = (rect.width() / step).ceil() as usize + 1;
        for i in first..=first + count {
            let x = self.row_end(i * each);
            if is_sequence || is_far && i % 5 != 0 {
                let line = Stroke::new(1.0, theme::GRAY);
                painter.vline(x, rect.center().y - 4.0..=rect.center().y + 4.0, line);
            } else {
                let at = pos2(x, rect.center().y);
                let font = FontId::proportional(10.0);
                painter.text(at, Align2::CENTER_CENTER, i.to_string(), font, theme::GRAY);
            }
            if is_sequence || !is_far {
                let ends = [x + 10.0, x + step - 10.0].map(|x| pos2(x, rect.center().y));
                let line = Stroke::new(1.0, Color32::from_rgb(0xb4, 0xb9, 0xd6));
                painter.extend(Shape::dashed_line(&ends, line, 2.0, 2.0));
            }
        }

        // The handle, which can be dragged, and the number beside it.
        let now = self.row_length();
        let id = ui.id().with("row-length");
        let from = self.row_end(now);
        let x = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(from);
        let box_of = Rect::from_center_size(pos2(x, rect.center().y), vec2(16.0, 14.0));
        let r = ui.interact(box_of, id.with("handle"), Sense::drag());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Slider, true, "Row length"));
        let count_at = |x: f32| {
            let n = ((x - self.row_end(0)) / step).round().max(1.0) as usize;
            (n * each).min(MOST)
        };
        let mut wanted = None;
        let mut shown = now;
        if r.dragged()
            && let Some(p) = r.interact_pointer_pos()
        {
            shown = count_at(p.x);
            ui.data_mut(|d| d.insert_temp(id, p.x));
            let over = ui
                .ctx()
                .layer_painter(egui::LayerId::new(egui::Order::Foreground, id.with("line")));
            let down = rect.bottom()..=ui.max_rect().bottom();
            over.vline(p.x, down, Stroke::new(1.0, theme::PRIMARY));
        }
        if r.drag_stopped() {
            wanted = Some(count_at(x));
            ui.data_mut(|d| d.remove::<f32>(id));
        }
        let (l, t) = (box_of.left(), box_of.top());
        let shape = [(0.0, 0.0), (16.0, 0.0), (16.0, 7.0), (8.0, 14.0), (0.0, 7.0)];
        let shape = shape.map(|(x, y)| pos2(l + x, t + y)).to_vec();
        let edge = Stroke::new(1.0, Color32::from_rgb(0xb4, 0xb9, 0xd6));
        painter.add(Shape::convex_polygon(shape, theme::LINE, edge));

        let left = (x + 10.0).clamp(rect.left(), (rect.right() - 36.0).max(rect.left()));
        let place = Rect::from_min_size(pos2(left, rect.top() + 3.0), vec2(35.0, 22.0));
        let typed = id.with("typed");
        let mut text =
            ui.data(|d| d.get_temp::<String>(typed)).unwrap_or_else(|| shown.to_string());
        let field =
            theme::line(&mut text).id(id.with("input")).horizontal_align(egui::Align::Center);
        let r = ui.put(place, field.margin(vec2(2.0, 2.0)));
        let r = r.on_hover_text("Number of monomers in a line");
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(typed, text.clone()));
        }
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(typed));
            wanted = text.trim().parse().ok().filter(|n| *n > 0);
        }
        if let Some(n) = wanted.filter(|n| *n != now) {
            self.set_row_length(n);
        }
    }
}
