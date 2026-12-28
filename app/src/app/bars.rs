//! The toolbars around the canvas.

use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, vec2};
use ketcher_core::create::Draft;
use ketcher_core::elements::element;

use super::Ketcher;
use super::commands::{ATOMS, Button, CHEMISTRY, COPIES, LEFT, LEFT_MACRO, RINGS, TOP};
use crate::canvas;
use crate::dialogs::Dialog;
use crate::settings;
use crate::theme::{self, icon_button};

/// A small arrow that points down, or up.
pub fn chevron(ui: &Ui, at: Pos2, up: bool, ink: Color32) {
    let y = if up { -2.0 } else { 2.0 };
    let points = vec![at + vec2(-4.0, -y), at + vec2(0.0, y), at + vec2(4.0, -y)];
    ui.painter().line(points, Stroke::new(1.4, ink));
}

fn tip_keys(keys: &str) -> String {
    if cfg!(target_os = "macos") { keys.replace("Ctrl", "Cmd") } else { keys.into() }
}

fn tip(name: &str, keys: &str) -> String {
    let keys = tip_keys(keys);
    if keys.is_empty() { name.into() } else { format!("{name} ({keys})") }
}

impl Ketcher {
    fn top_group(&mut self, ui: &mut Ui, group: &[Button]) {
        let ctx = ui.ctx().clone();
        for (id, name, keys) in group {
            let on = match *id {
                "undo" => self.editor.can_undo(),
                "redo" => self.editor.can_redo(),
                "copy" | "cut" => !self.editor.selection.is_empty(),
                _ => true,
            };
            let tip = tip(name, keys);
            let r = ui.add_enabled_ui(on, |ui| icon_button(ui, id, &tip, false)).inner;
            if *id == "copy" {
                self.copy_menu(ui, &r);
            } else if r.clicked() {
                self.run(&ctx, id);
            }
        }
    }

    pub(super) fn top_bar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 4.0;
        let divide = |ui: &mut Ui| {
            let (r, _) = ui.allocate_exact_size(vec2(9.0, 28.0), Sense::hover());
            let y = egui::Rangef::new(r.center().y - 8.5, r.center().y + 8.5);
            ui.painter().vline(r.center().x, y, Stroke::new(1.0, theme::FAINT));
        };
        let (right, left) = TOP.split_last().expect("groups");
        ui.horizontal(|ui| {
            for (i, group) in left.iter().enumerate() {
                if self.is_macro && i == CHEMISTRY {
                    continue;
                }
                if i > 0 {
                    divide(ui);
                }
                self.top_group(ui, group);
            }
            if self.is_macro {
                divide(ui);
                self.layout_buttons(ui);
                if self.panel.layout == 0 {
                    divide(ui);
                    let on = self.can_arrange_ring();
                    let name = "Arrange as a Ring (Shift+Alt+C)";
                    let r =
                        ui.add_enabled_ui(on, |ui| icon_button(ui, "arrange-ring", name, false));
                    if r.inner.clicked() {
                        self.arrange_ring();
                    }
                }
            }
            if self.is_sequence() {
                divide(ui);
                self.typing_buttons(ui);
            }
            if self.is_macro {
                divide(ui);
                let on = self.measuring.shown;
                let name = "Calculate properties";
                if theme::icon_button(ui, "calculate-properties", name, on).clicked() {
                    self.measuring.shown = !on;
                    self.measure_soon();
                }
            }
            if self.worker.is_busy() {
                ui.add(egui::Spinner::new().size(16.0).color(theme::PRIMARY));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.zoom_menu(ui);
                divide(ui);
                ui.allocate_ui_with_layout(
                    vec2(right.len() as f32 * 32.0 - 4.0, 28.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| self.top_group(ui, right),
                );
                divide(ui);
                self.mode_menu(ui);
                if self.worker.is_missing() {
                    let orange = Color32::from_rgb(170, 80, 0);
                    ui.colored_label(orange, "No Indigo").on_hover_text(
                        "Layout, SMILES, InChI, checks and calculated values need the Indigo \
                         library. Run scripts/fetch-engine.py to get it.",
                    );
                }
            });
        });
    }

    /// The corner of the Copy button, or a right click on it, opens the other ways.
    fn copy_menu(&mut self, ui: &mut Ui, r: &egui::Response) {
        let ctx = ui.ctx().clone();
        let c = r.rect.right_bottom() - vec2(1.0, 1.0);
        let points = vec![c, c - vec2(6.0, 0.0), c - vec2(0.0, 6.0)];
        ui.painter().add(egui::Shape::convex_polygon(points, theme::TEXT, Stroke::NONE));
        let area = Rect::from_min_max(c - vec2(10.0, 10.0), c);
        let corner = ui.interact(area, ui.id().with("copy-menu"), Sense::click());
        corner.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Ways to copy")
        });
        if r.clicked() {
            self.run(&ctx, "copy");
        }
        let toggled = corner.clicked() || r.secondary_clicked();
        egui::Popup::from_response(r)
            .open_memory(toggled.then_some(egui::SetOpenCommand::Toggle))
            .gap(6.0)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (id, name, keys) in COPIES {
                        let on = id != "copy" || !self.editor.selection.is_empty();
                        let button = |ui: &mut Ui| icon_button(ui, id, &tip(name, keys), false);
                        if ui.add_enabled_ui(on, button).inner.clicked() {
                            self.run(&ctx, id);
                        }
                    }
                });
            });
    }

    /// Which format Copy produces.
    fn copy_format(&mut self, ui: &mut Ui) {
        let name = settings::COPY[self.settings.copy_format.min(3)].0;
        let r = theme::button(ui, &format!("Copy format: {name}     "), true, true);
        // The arrow, which the font does not have.
        let c = r.rect.right_center() - vec2(13.0, 0.0);
        let points = vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)];
        ui.painter().add(egui::Shape::convex_polygon(points, Color32::WHITE, Stroke::NONE));
        egui::Popup::menu(&r).align(egui::RectAlign::TOP_END).show(|ui| {
            ui.set_width(170.0);
            for (i, (_, name)) in settings::COPY.iter().enumerate() {
                let on = i == self.settings.copy_format;
                if ui.selectable_label(on, *name).clicked() {
                    self.settings.copy_format = i;
                }
            }
        });
    }

    fn zoom_menu(&mut self, ui: &mut Ui) {
        let (rect, r) = ui.allocate_exact_size(vec2(60.0, 28.0), Sense::click());
        let percent = format!("{:.0}%", self.zoom * 100.0);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Zoom"));
        let ink = if r.hovered() { theme::PRIMARY_HOVER } else { theme::TEXT };
        let font = egui::FontId::new(14.0, egui::FontFamily::Name("canvas-bold".into()));
        let left = egui::Align2::LEFT_CENTER;
        ui.painter().text(rect.left_center() + vec2(4.0, 0.0), left, percent, font, ink);
        chevron(ui, rect.right_center() - vec2(9.0, 0.0), false, ink);
        egui::Popup::menu(&r).show(|ui| {
            ui.set_width(130.0);
            let mut line = |name: &str, keys: &str| {
                let b = egui::Button::new(name).shortcut_text(tip_keys(keys)).frame(true);
                let b = b.stroke(Stroke::NONE).min_size(vec2(130.0, 24.0));
                ui.add(b).clicked()
            };
            if line("Zoom In", "Ctrl+=") {
                self.step_zoom(1);
            }
            if line("Zoom Out", "Ctrl+-") {
                self.step_zoom(-1);
            }
            if line("Fit", "") {
                self.center_soon = true;
            }
            for z in [0.5, 0.7, 1.0, 1.5, 2.0, 3.0, 4.0] {
                if line(&format!("{:.0}%", z * 100.0), "") {
                    self.zoom_to(z, self.canvas.center());
                }
            }
        });
    }

    pub(super) fn left_bar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
        let (groups, mut at) = if self.is_macro {
            (LEFT_MACRO, LEFT.iter().map(|g| g.len()).sum())
        } else {
            (LEFT, 0)
        };
        for group in groups {
            theme::group(egui::Margin::same(4)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for button in *group {
                    self.left_button(ui, button, at);
                    at += 1;
                }
            });
        }
    }

    fn left_button(&mut self, ui: &mut Ui, button: &[Button], at: usize) {
        let ctx = ui.ctx().clone();
        let shown = button.iter().find(|b| b.0 == self.last_used[at]).unwrap_or(&button[0]);
        let on = self.active == shown.0;
        let enabled = match shown.0 {
            "enhanced-stereo" => Dialog::stereo(self).is_some(),
            "create-monomer" => Draft::is_possible(&self.editor.doc, &self.editor.selection),
            _ => true,
        };
        let show = |ui: &mut Ui| icon_button(ui, shown.0, &tip(shown.1, shown.2), on);
        let r = ui.add_enabled_ui(enabled, show).inner;
        if r.clicked() {
            self.run(&ctx, shown.0);
        }
        if button.len() < 2 {
            return;
        }
        // A corner to say there is more; the menu opens on a second or right click.
        let c = r.rect.right_bottom() - vec2(1.0, 1.0);
        let corner = vec![c, c - vec2(6.0, 0.0), c - vec2(0.0, 6.0)];
        let ink = if on { Color32::WHITE } else { Color32::BLACK };
        ui.painter().add(egui::Shape::convex_polygon(corner, ink, Stroke::NONE));
        let toggled = r.clicked() && on || r.secondary_clicked() || r.long_touched();
        egui::Popup::from_response(&r)
            .open_memory(toggled.then_some(egui::SetOpenCommand::Toggle))
            .align(egui::RectAlign::RIGHT_START)
            .gap(6.0)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|ui| {
                egui::Grid::new(button[0].0).spacing([4.0, 4.0]).show(ui, |ui| {
                    for (i, (id, name, keys)) in button.iter().enumerate() {
                        let on = self.active == *id;
                        if icon_button(ui, id, &tip(name, keys), on).clicked() {
                            self.run(&ctx, id);
                        }
                        if i % 15 == 14 {
                            ui.end_row();
                        }
                    }
                });
            });
    }

    pub(super) fn right_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
        let mut picked: Option<String> = None;
        let recent = self.recent.clone();
        theme::group(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (n, label) in ATOMS.iter().chain(&recent).enumerate() {
                if n == 5 || n == ATOMS.len() {
                    let (r, _) = ui.allocate_exact_size(vec2(28.0, 6.0), Sense::hover());
                    let line = Stroke::new(1.5, theme::LINE);
                    ui.painter().hline(r.x_range(), r.center().y, line);
                }
                let e = element(label).expect("a known element");
                let on = self.active == format!("atom-{label}");
                let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                let kind = egui::WidgetType::Button;
                r.widget_info(|| egui::WidgetInfo::selected(kind, true, on, *label));
                let ink = theme::tool_background(ui, &r, on, canvas::color(e.color));
                let font = egui::FontId::new(14.0, egui::FontFamily::Name("canvas-bold".into()));
                let middle = egui::Align2::CENTER_CENTER;
                ui.painter().text(rect.center(), middle, *label, font, ink);
                if r.on_hover_text(e.title).clicked() {
                    picked = Some(format!("atom-{label}"));
                }
            }
            if icon_button(ui, "period-table", "Periodic Table", false).clicked() {
                picked = Some("period-table".into());
            }
        });
        theme::group(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            if icon_button(ui, "any-atom", "Any atom (A)", self.active == "atom-A").clicked() {
                picked = Some("atom-A".into());
            }
            if icon_button(ui, "extended-table", "Extended Table", false).clicked() {
                picked = Some("extended-table".into());
            }
        });
        if let Some(id) = picked {
            self.run(&ctx, &id);
        }
    }

    pub(super) fn bottom_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            if !self.is_macro {
                theme::group(egui::Margin::same(4)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for (id, name, keys) in RINGS {
                        if icon_button(ui, id, &tip(name, keys), self.active == id).clicked() {
                            self.run(&ctx, id);
                        }
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                self.copy_format(ui);
            });
        });
    }
}
