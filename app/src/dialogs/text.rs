//! The editor of formatted text.

use egui::{Context, Ui};
use ketcher_core::geom::Vec2;
use ketcher_core::model::{Id, Text};
use ketcher_core::scene::text_size;

use super::parts::{APPLY, Answer, window};
use crate::app::Ketcher;
use crate::rich::Rich;
use crate::theme;

const SYMBOLS: &str = "\u{b0}\u{b1}\u{b7}\u{d7}\u{2190}\u{2191}\u{2192}\u{2193}\u{2194}\u{21cc}\
    \u{2206}\u{221e}\u{2248}\u{2260}\u{2264}\u{2265}\u{3b1}\u{3b2}\u{3b3}\u{3b4}\u{3b5}\u{3b8}\
    \u{3bb}\u{3bc}\u{3bd}\u{3c0}\u{3c3}\u{3c4}\u{3c6}\u{3c8}\u{3c9}\u{393}\u{394}\u{3a3}\u{3a9}";

pub(super) fn text_editor(
    app: &mut Ketcher,
    ctx: &Context,
    id: Option<Id>,
    at: Vec2,
    rich: &mut Rich,
) -> bool {
    let size = app.settings.font_size as f32;
    let answer = window(ctx, "Text Editor", 420.0, APPLY, true, |ui| {
        ui.horizontal(|ui| {
            let next = rich.next.clone();
            let button = |ui: &mut Ui, icon: &str, name: &str, on: bool| {
                theme::icon_button(ui, icon, name, on).clicked()
            };
            if button(ui, "text-bold", "Bold", next.bold) {
                rich.apply(|r| r.bold = !next.bold);
            }
            if button(ui, "text-italic", "Italic", next.italic) {
                rich.apply(|r| r.italic = !next.italic);
            }
            if button(ui, "text-subscript", "Subscript", next.subscript) {
                rich.apply(|r| (r.subscript, r.superscript) = (!next.subscript, false));
            }
            if button(ui, "text-superscript", "Superscript", next.superscript) {
                rich.apply(|r| (r.subscript, r.superscript) = (false, !next.superscript));
            }
            ui.menu_button("\u{3a9}", |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(230.0);
                    for c in SYMBOLS.chars() {
                        if ui.button(c.to_string()).clicked() {
                            rich.insert(&c.to_string());
                        }
                    }
                });
            });
            let mut px = next.size.unwrap_or(f64::from(size)) as u32;
            let l = ui.label("Font Size");
            let drag = ui.add(egui::DragValue::new(&mut px).range(4..=144)).labelled_by(l.id);
            if drag.changed() {
                rich.apply(|r| r.size = Some(px.into()));
            }
        });
        rich.show(ui, size).request_focus();
        Answer::Stay
    });
    if answer == Answer::Apply {
        let options = app.editor.options.clone();
        let paragraphs = rich.paragraphs();
        let empty = rich.text.trim().is_empty();
        app.editor.edit(|s| {
            let pos = id.and_then(|i| s.texts.get(i)).map_or(at, |t| t.pos);
            let mut text = Text { pos, paragraphs, ..Text::default() };
            text.size = text_size(&text, &options);
            match id {
                Some(i) if empty => drop(s.texts.remove(i)),
                Some(i) => {
                    if let Some(t) = s.texts.get_mut(i) {
                        *t = text;
                    }
                }
                None if empty => {}
                None => drop(s.texts.add(text)),
            }
        });
    }
    answer == Answer::Stay
}
