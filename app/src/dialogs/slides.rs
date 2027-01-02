//! Choosing among the structures of a PowerPoint file.

use egui::{Color32, Context, Ui, vec2};
use ketcher_core::geom::{Rect, v2};
use ketcher_core::model::Struct;
use ketcher_core::scene::Scene;

use super::parts::{Answer, window};
use crate::app::Ketcher;
use crate::canvas::{self, View};
use crate::error::Result;
use crate::theme;
use crate::worker::Purpose;

pub struct SlidesForm {
    name: String,
    /// Binary ChemDraw.
    files: Vec<Vec<u8>>,
    /// What came of those that were looked at.
    read: Vec<Option<Result<(Struct, Scene)>>>,
    chosen: usize,
    /// The one Indigo is reading.
    job: Option<(u64, usize)>,
}

impl SlidesForm {
    pub fn new(name: String, files: Vec<Vec<u8>>) -> SlidesForm {
        let read = files.iter().map(|_| None).collect();
        SlidesForm { name, files, read, chosen: 0, job: None }
    }

    /// Take what Indigo made of one.
    pub fn arrived(&mut self, app: &Ketcher, job: u64, result: Result<Struct>) {
        if let Some((_, i)) = self.job.take_if(|j| j.0 == job) {
            self.read[i] = Some(result.map(|s| {
                let scene = Scene::new(&s, &app.editor.options);
                (s, scene)
            }));
        }
    }

    pub(super) fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
        let i = self.chosen;
        if self.job.is_none() && self.read.get(i).is_some_and(Option::is_none) {
            self.job = Some((app.read_slide(&self.files[i]), i));
        }
        let ready = matches!(self.read.get(i), Some(Some(Ok(_))));
        let buttons = &["Add to Canvas", "Cancel", "<Open as New Project"];
        let answer = window(ctx, "Open Structure", 600.0, buttons, ready, |ui| {
            ui.label(format!("File: {}", self.name));
            if self.files.is_empty() {
                ui.label("No embedded structures found in the file");
                return Answer::Stay;
            }
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(150.0);
                    ui.label(theme::bold("Select structure"));
                    let list = egui::ScrollArea::vertical().max_height(320.0).auto_shrink(false);
                    list.show_rows(ui, 24.0, self.files.len(), |ui, rows| {
                        for n in rows {
                            let failed = matches!(self.read[n], Some(Err(_)));
                            let mut text =
                                egui::RichText::new(format!("Structure {}", n + 1)).size(13.0);
                            if failed {
                                text = text.color(theme::ERROR);
                            }
                            let line = egui::Button::selectable(self.chosen == n, text);
                            if ui.add_sized([140.0, 24.0], line).clicked() {
                                self.chosen = n;
                            }
                        }
                    });
                });
                picture(ui, app, vec2(410.0, 344.0), self.read[self.chosen].as_ref());
            });
            Answer::Stay
        });
        let purpose = match answer {
            Answer::Stay => return true,
            Answer::Cancel => return false,
            Answer::Apply => Purpose::Insert,
            Answer::Other => Purpose::Open,
        };
        if let Some(Some(Ok((s, _)))) = self.read.get_mut(i).map(Option::take) {
            app.arrived(s, &purpose);
        }
        false
    }
}

/// A structure that is being read, what came of it, or why not.
pub(super) fn picture(
    ui: &mut Ui,
    app: &mut Ketcher,
    size: egui::Vec2,
    read: Option<&Result<(Struct, Scene)>>,
) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let stroke = egui::Stroke::new(1.0, theme::LINE);
    ui.painter().rect(rect, 4.0, Color32::WHITE, stroke, egui::StrokeKind::Inside);
    let inside = rect.shrink(12.0);
    match read {
        None => {
            let middle = egui::Rect::from_center_size(rect.center(), vec2(32.0, 32.0));
            ui.put(middle, egui::Spinner::new());
        }
        Some(Err(e)) => {
            let text = egui::Label::new(format!("Error: {e}")).wrap();
            ui.put(inside, text);
        }
        Some(Ok((s, scene))) => {
            let bounds = scene.bounds().unwrap_or(Rect::centered(v2(0.0, 0.0), 1.0, 1.0));
            let view = View::fit(bounds, inside, 1.0);
            let painter = ui.painter_at(rect);
            canvas::paint(&painter, &view, scene, s, &mut app.pictures, 1.0);
        }
    }
}
