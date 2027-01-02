//! Typing a name to get its structure.

use egui::{Context, vec2};
use ketcher_core::model::Struct;
use ketcher_core::scene::{Options, Scene};

use super::parts::{Answer, window};
use super::slides::picture;
use crate::app::Ketcher;
use crate::error::Result;
use crate::theme;
use crate::worker::Purpose;

#[derive(Default)]
pub struct NameForm {
    pub name: String,
    /// What Indigo is drawing, or drew last.
    asked: String,
    job: Option<u64>,
    read: Option<Result<(Struct, Scene)>>,
}

impl NameForm {
    /// Take what the name stands for.
    pub fn arrived(&mut self, options: &Options, job: u64, result: Result<Struct>) {
        if self.job.take_if(|j| *j == job).is_some() {
            self.read = Some(result.map(|s| {
                let scene = Scene::new(&s, options);
                (s, scene)
            }));
        }
    }

    /// Whether the picture is that of the name as it is now.
    pub fn is_ready(&self) -> bool {
        self.job.is_none() && self.asked == self.name.trim() && matches!(self.read, Some(Ok(_)))
    }

    pub(super) fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
        let buttons = &["Add to Canvas", "Cancel", "<Open as New Project"];
        let ready = self.is_ready();
        let mut entered = false;
        let answer = window(ctx, "Structure from Name", 480.0, buttons, ready, |ui| {
            let edit = egui::TextEdit::singleline(&mut self.name)
                .hint_text("aspirin, or 2-(acetyloxy)benzoic acid")
                .margin(vec2(7.0, 6.0));
            let edit = ui.add(edit.desired_width(456.0));
            edit.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Chemical name")
            });
            entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if !edit.has_focus() {
                edit.request_focus();
            }
            let empty = self.name.trim().is_empty();
            match &self.read {
                Some(Err(e)) if !empty => {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(456.0, 300.0), egui::Sense::hover());
                    let text = egui::RichText::new(e.to_string()).color(theme::GRAY);
                    ui.put(rect, egui::Label::new(text).wrap());
                }
                Some(Ok(_)) if !empty => {
                    picture(ui, app, vec2(456.0, 300.0), self.read.as_ref());
                }
                _ => drop(ui.allocate_exact_size(vec2(456.0, 300.0), egui::Sense::hover())),
            }
            Answer::Stay
        });
        let name = self.name.trim();
        if self.job.is_none() && self.asked != name && !name.is_empty() {
            self.asked = name.into();
            self.job = Some(app.read_name(name));
        }
        let purpose = match answer {
            Answer::Stay if entered && ready => Purpose::Insert,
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
}
