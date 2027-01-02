//! Typing a name to get its structure.

use egui::{Context, vec2};
use ketcher_core::model::Struct;
use ketcher_core::scene::{Options, Scene};

use super::parts::{Answer, window};
use super::slides::picture;
use crate::app::Ketcher;
use crate::error::Result;
use crate::names;
use crate::theme;
use crate::worker::Purpose;

/// How many names are offered at once.
const HINTS: usize = 11;

#[derive(Default)]
pub struct NameForm {
    pub name: String,
    /// What the hints are for.
    typed: String,
    hints: Vec<&'static str>,
    /// The hint to take; without one it is the name as it was typed.
    chosen: Option<usize>,
    /// Enter was pressed before the structure was there.
    is_wanted: bool,
    /// What Indigo is drawing, or drew last.
    asked: String,
    job: Option<u64>,
    read: Option<Result<(Struct, Scene)>>,
}

impl NameForm {
    /// Take what the name stands for.
    pub fn arrived(&mut self, options: &Options, job: u64, result: Result<Struct>) {
        if self.job.take_if(|j| *j == job).is_none() {
            return;
        }
        // What was typed is not a name yet: offer the first that it can become.
        if result.is_err() && self.chosen.is_none() && self.asked == self.target() {
            self.chosen = (!self.hints.is_empty()).then_some(0);
            if self.chosen.is_some() {
                return;
            }
        }
        self.read = Some(result.map(|s| {
            let scene = Scene::new(&s, options);
            (s, scene)
        }));
    }

    /// The name that is to be drawn.
    pub fn target(&self) -> &str {
        self.chosen.and_then(|i| self.hints.get(i)).map_or(self.name.trim(), |n| n)
    }

    /// Whether the picture is that of the name to be drawn.
    pub fn is_ready(&self) -> bool {
        self.job.is_none() && self.asked == self.target() && matches!(self.read, Some(Ok(_)))
    }

    /// Arrows go through the hints, Tab takes one over to go on from.
    fn keys(&mut self, ctx: &Context) {
        let pressed = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        if pressed(egui::Key::ArrowDown) && !self.hints.is_empty() {
            let next = self.chosen.map_or(0, |i| i + 1);
            self.chosen = Some(next.min(self.hints.len() - 1));
        }
        if pressed(egui::Key::ArrowUp) {
            self.chosen = self.chosen.and_then(|i| i.checked_sub(1));
        }
        if pressed(egui::Key::Tab) && self.chosen.is_some() {
            self.name = self.target().into();
        }
    }

    pub(super) fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
        self.keys(ctx);
        let buttons = &["Add to Canvas", "Cancel", "<Open as New Project"];
        let ready = self.is_ready();
        let answer = window(ctx, "Structure from Name", 640.0, buttons, ready, |ui| {
            let output = egui::TextEdit::singleline(&mut self.name)
                .hint_text("aspirin, or 2-(acetyloxy)benzoic acid")
                .margin(vec2(7.0, 6.0))
                .desired_width(616.0)
                .show(ui);
            let edit = output.response;
            edit.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Chemical name")
            });
            self.is_wanted |= edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if !edit.has_focus() {
                edit.request_focus();
            }
            if self.typed != self.name {
                self.typed = self.name.clone();
                (self.chosen, self.is_wanted) = (None, false);
                self.hints = names::hints(&self.name, HINTS);
                // Text that came from a hint ends where it does.
                let end = egui::text::CCursor::new(self.name.chars().count());
                if self.hints.contains(&self.name.as_str()) {
                    let mut state = output.state;
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                    state.store(ui.ctx(), edit.id);
                }
            }
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(210.0);
                    ui.set_min_height(300.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (i, hint) in self.hints.iter().enumerate() {
                        let text = egui::RichText::new(*hint).size(13.0);
                        let line = egui::Button::selectable(self.chosen == Some(i), text);
                        let line = line.truncate().min_size(vec2(210.0, 24.0));
                        let line = ui.add(line.right_text(""));
                        if line.clicked() {
                            self.chosen = Some(i);
                        }
                        self.is_wanted |= line.double_clicked();
                    }
                });
                self.picture(ui, app);
            });
            Answer::Stay
        });
        let name = self.target().to_string();
        if self.job.is_none() && self.asked != name && !name.is_empty() {
            self.job = Some(app.read_name(&name));
            self.asked = name;
        }
        let purpose = match answer {
            Answer::Stay if self.is_wanted && self.is_ready() => Purpose::Insert,
            Answer::Stay => return true,
            Answer::Cancel => return false,
            Answer::Apply => Purpose::Insert,
            Answer::Other => Purpose::Open,
        };
        if let Some(Ok((s, _))) = self.read.take() {
            app.arrived(s, &purpose);
        }
        false
    }

    fn picture(&self, ui: &mut egui::Ui, app: &mut Ketcher) {
        let size = vec2(398.0, 300.0);
        match &self.read {
            Some(Ok(_)) if !self.target().is_empty() => picture(ui, app, size, self.read.as_ref()),
            Some(Err(e)) if !self.target().is_empty() => {
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let text = egui::RichText::new(e.to_string()).color(theme::GRAY);
                ui.put(rect, egui::Label::new(text).wrap());
            }
            _ => drop(ui.allocate_exact_size(size, egui::Sense::hover())),
        }
    }
}
