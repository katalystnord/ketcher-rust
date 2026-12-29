//! The window every dialog is in, and the rows and fields inside it.

use egui::{Color32, Context, Key, Ui, vec2};

use crate::app::chevron;
use crate::theme;

#[derive(PartialEq, Clone, Copy)]
pub enum Answer {
    Stay,
    Cancel,
    Apply,
    /// The button on the left.
    Other,
}

/// A window in the middle, with everything behind it out of reach. The first
/// button is the main one; one that starts with `<` goes to the left.
pub fn window(
    ctx: &Context,
    title: &str,
    width: f32,
    buttons: &[&str],
    ready: bool,
    content: impl FnOnce(&mut Ui) -> Answer,
) -> Answer {
    let modal = egui::Modal::new(egui::Id::new(("dialog", title)))
        .backdrop_color(Color32::from_black_alpha(36))
        .frame(egui::Frame::new().fill(Color32::WHITE).corner_radius(8.0));
    let modal = modal.show(ctx, |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        let (head, _) = ui.allocate_exact_size(vec2(width, 36.0), egui::Sense::hover());
        let font = egui::FontId::proportional(14.0);
        let at = head.left_center() + vec2(12.0, 0.0);
        ui.painter().text(at, egui::Align2::LEFT_CENTER, title, font, theme::TEXT);
        let line = egui::Stroke::new(1.0, theme::DISABLED);
        ui.painter().hline(head.x_range(), head.bottom(), line);
        let cross = head.right_center() - vec2(20.0, 0.0);
        let cross = egui::Rect::from_center_size(cross, vec2(24.0, 24.0));
        let close = ui.interact(cross, ui.id().with("close"), egui::Sense::click());
        close.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Close window")
        });
        if close.hovered() {
            ui.painter().rect_filled(cross, 4.0, theme::LIGHT);
        }
        theme::paint_icon(ui, "close", cross.shrink(2.0), Color32::BLACK);

        let body = egui::Frame::new().inner_margin(egui::Margin::same(12));
        let mut answer = body
            .show(ui, |ui| {
                ui.set_width(width - 24.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.spacing_mut().text_edit_width = f32::INFINITY;
                content(ui)
            })
            .inner;
        let foot = egui::Margin { left: 12, right: 12, top: 4, bottom: 12 };
        egui::Frame::new().inner_margin(foot).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_width(width - 24.0);
                for name in buttons.iter().filter_map(|b| b.strip_prefix('<')) {
                    if theme::button(ui, name, false, ready).clicked() {
                        answer = Answer::Other;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (i, b) in buttons.iter().filter(|b| !b.starts_with('<')).enumerate() {
                        let applies = i == 0 && *b != "Close";
                        if theme::button(ui, b, i == 0, ready || !applies).clicked() {
                            answer = if applies { Answer::Apply } else { Answer::Cancel };
                        }
                    }
                });
            });
        });
        if close.clicked() { Answer::Cancel } else { answer }
    });
    let typed = ctx.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.any());
    let several_lines = matches!(title, "Text Editor" | "Open Structure" | "Save Structure");
    if modal.should_close() {
        Answer::Cancel
    } else if typed && ready && !several_lines && buttons[0] != "Close" {
        Answer::Apply
    } else {
        modal.inner
    }
}

/// Width for a field: a column of a grid, or the whole line below its label.
fn wide(ui: &Ui) -> f32 {
    let width = ui.spacing().text_edit_width;
    if width.is_finite() { width } else { ui.available_width() }
}

pub(super) const APPLY: &[&str] = &["Apply", "Cancel"];

pub(super) fn row<T>(ui: &mut Ui, label: &str, content: impl FnOnce(&mut Ui) -> T) -> T {
    let l = ui.label(label);
    let out = ui.scope(content);
    out.response.labelled_by(l.id);
    ui.end_row();
    out.inner
}

pub fn field(ui: &mut Ui, label: &str, text: &mut String, valid: bool) {
    edit(ui, label, text, valid);
}

/// The same, to do something with what is typed in.
pub fn edit(ui: &mut Ui, label: &str, text: &mut String, valid: bool) -> egui::Response {
    let l = ui.label(label);
    let edit = outlined(ui, valid, |ui| {
        let width = wide(ui);
        ui.add(theme::line(text).desired_width(width)).labelled_by(l.id)
    });
    ui.end_row();
    edit
}

/// Start in a field, with what is there to be replaced by typing.
pub fn focus_all(ui: &Ui, edit: &egui::Response, text: &str) {
    edit.request_focus();
    let mut state = egui::TextEdit::load_state(ui.ctx(), edit.id).unwrap_or_default();
    let all = egui::text::CCursorRange::two(
        egui::text::CCursor::new(0),
        egui::text::CCursor::new(text.chars().count()),
    );
    state.cursor.set_char_range(Some(all));
    state.store(ui.ctx(), edit.id);
}

/// Show fields with a wrong value in red.
pub fn outlined<T>(ui: &mut Ui, valid: bool, content: impl FnOnce(&mut Ui) -> T) -> T {
    ui.scope(|ui| {
        if !valid {
            let w = &mut ui.visuals_mut().widgets;
            for look in [&mut w.inactive, &mut w.hovered, &mut w.active] {
                look.bg_stroke.color = theme::ERROR;
            }
            ui.visuals_mut().selection.stroke.color = theme::ERROR;
        }
        content(ui)
    })
    .inner
}

pub fn combo<T: AsRef<str>>(ui: &mut Ui, label: &str, value: &mut usize, names: &[T]) {
    let l = ui.label(label);
    let width = wide(ui);
    egui::ComboBox::from_id_salt(label)
        .width(width)
        .icon(|ui, rect, look, open| chevron(ui, rect.center(), open, look.fg_stroke.color))
        .show_index(ui, value, names.len(), |i| names[i].as_ref().to_string())
        .labelled_by(l.id);
    ui.end_row();
}

/// A choice between values, the first of which is not a number.
pub(super) fn number<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    all: &[(T, &str)],
) {
    let mut at = all.iter().position(|a| a.0 == *value).unwrap_or(0);
    let names: Vec<&str> = all.iter().map(|a| a.1).collect();
    let before = at;
    combo(ui, label, &mut at, &names);
    if at != before {
        *value = all[at].0;
    }
}

pub fn grid<T>(ui: &mut Ui, id: &str, content: impl FnOnce(&mut Ui) -> T) -> T {
    let rows = egui::Grid::new(id).num_columns(2).spacing([12.0, 7.0]);
    rows.show(ui, |ui| {
        ui.spacing_mut().text_edit_width = 170.0;
        content(ui)
    })
    .inner
}

/// Longest custom query Ketcher takes.
const QUERY_LENGTH: usize = 40;

pub(super) fn query_field(
    ui: &mut Ui,
    query: &mut Option<String>,
    start: impl FnOnce() -> String,
) -> bool {
    let mut on = query.is_some();
    if theme::check(ui, &mut on, "Custom Query").changed() {
        *query = on.then(start);
    }
    let Some(q) = query else { return true };
    let width = ui.available_width();
    ui.add(theme::line(q).desired_width(width));
    let fine = !q.trim().is_empty() && !q.contains(' ') && q.len() <= QUERY_LENGTH;
    if !fine {
        let text = format!("1 to {QUERY_LENGTH} characters, without spaces");
        ui.colored_label(theme::ERROR, text);
    }
    fine
}

/// A text field with a list of usual values beside it.
pub(super) fn suggest(ui: &mut Ui, label: &str, text: &mut String, all: &[&str]) {
    let l = ui.label(label);
    ui.horizontal(|ui| {
        let width = ui.available_width() - if all.is_empty() { 0.0 } else { 36.0 };
        outlined(ui, !text.is_empty(), |ui| {
            ui.add(theme::line(text).desired_width(width)).labelled_by(l.id);
        });
        if !all.is_empty() {
            let r = ui.add(egui::Button::new("").min_size(vec2(28.0, 24.0)));
            chevron(ui, r.rect.center(), false, theme::TEXT);
            egui::Popup::menu(&r).show(|ui| {
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for v in all {
                        if ui.selectable_label(text == v, *v).clicked() {
                            *text = v.to_string();
                        }
                    }
                });
            });
        }
    });
}
