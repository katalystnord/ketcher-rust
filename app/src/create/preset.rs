//! What the Create Monomer dialog shows for a nucleotide preset: a page for
//! the whole and one for each part, whose atoms are marked in the picture.

use std::collections::BTreeSet;

use egui::{Color32, Painter, Pos2, Response, Stroke, Ui, vec2};
use ketcher_core::create::{BASE, Draft, Nucleotide, PHOSPHATE};
use ketcher_core::model::Id;
use ketcher_core::monomers::Library;

use super::{BASES, CreateForm};
use crate::app::Ketcher;
use crate::dialogs::{combo, field, grid};
use crate::theme;

const PARTS: [&str; 3] = ["base", "sugar", "phosphate"];
const ACTIVE: Color32 = Color32::from_rgb(0xcd, 0xf1, 0xfc);
const INACTIVE: Color32 = Color32::from_rgb(0x00, 0xea, 0xff);

#[derive(Default)]
pub struct PresetForm {
    pub nucleotide: Nucleotide,
    /// The open page: the preset, or a part and one.
    pub tab: usize,
    /// Atoms that can be marked now.
    pub selected: BTreeSet<Id>,
    /// Where a box is being drawn from.
    from: Option<Pos2>,
    /// The type to change to, if the user agrees to lose this.
    pub wanted: Option<usize>,
}

impl PresetForm {
    /// What to say below the fields.
    pub fn problems(&self, draft: &Draft, library: &Library, is_tried: bool) -> Vec<&'static str> {
        if is_tried { self.nucleotide.problems(draft, library) } else { Vec::new() }
    }

    /// Behind the structure: the atoms of each part, and the selected ones.
    pub fn paint(
        &mut self,
        painter: &Painter,
        draft: &Draft,
        spot: &dyn Fn(Id) -> Pos2,
        r: f32,
        is_tried: bool,
    ) {
        let blob = |atoms: &BTreeSet<Id>, r: f32, color: Color32| {
            for id in atoms {
                painter.circle_filled(spot(*id), r, color);
            }
            for b in draft.part.bonds.values() {
                if atoms.contains(&b.begin) && atoms.contains(&b.end) {
                    let ends = [spot(b.begin), spot(b.end)];
                    painter.line_segment(ends, Stroke::new(2.0 * r, color));
                }
            }
        };
        // The open one is filled, the others have an outline.
        for part in (0..3).filter(|i| i + 1 != self.tab) {
            let atoms = self.nucleotide.atoms(draft, part);
            blob(&atoms, r, INACTIVE);
            blob(&atoms, r - 1.5, Color32::WHITE);
        }
        if self.tab > 0 {
            blob(&self.nucleotide.atoms(draft, self.tab - 1), r, ACTIVE);
        }
        self.selected.retain(|id| draft.part.atoms.contains(*id));
        blob(&self.selected, r * 0.8, crate::canvas::SELECTED);
        if is_tried {
            for id in self.nucleotide.wrong_atoms(draft) {
                painter.circle_stroke(spot(id), r, Stroke::new(1.5, theme::ERROR));
            }
        }
        let font = egui::FontId::new(11.0, egui::FontFamily::Name("canvas-bold".into()));
        for ([at, to], number) in self.nucleotide.inner_labels(draft) {
            let (at, to) = (spot(at), spot(to));
            let along = (to - at).normalized();
            let at = at + along * r + along.rot90() * (r * 0.9);
            let text = format!("R{number}");
            painter.text(at, egui::Align2::CENTER_CENTER, text, font.clone(), theme::GRAY);
        }
    }

    /// Select atoms by clicking or by a box around them; more of them with
    /// Shift.
    pub fn select(
        &mut self,
        ui: &Ui,
        r: &Response,
        draft: &Draft,
        spot: &dyn Fn(Id) -> Pos2,
        near: Option<Id>,
    ) {
        let more = ui.input(|i| i.modifiers.shift);
        if (r.clicked() || r.drag_started()) && !more {
            self.selected.clear();
        }
        if r.clicked() {
            self.selected.extend(near);
        }
        if r.drag_started() {
            self.from = ui.input(|i| i.pointer.press_origin());
        }
        let (Some(from), Some(to)) = (self.from, r.interact_pointer_pos()) else { return };
        let area = egui::Rect::from_two_pos(from, to);
        let line = Stroke::new(1.0, theme::PRIMARY);
        let painter = ui.painter_at(r.rect);
        painter.rect_stroke(area, 0.0, line, egui::StrokeKind::Middle);
        if r.drag_stopped() {
            self.selected.extend(draft.part.atoms.ids().filter(|id| area.contains(spot(*id))));
            self.from = None;
        }
    }
}

impl CreateForm {
    pub(super) fn preset_fields(&mut self, ui: &mut Ui) {
        let Some(mut form) = self.preset.take() else { return };
        if let Some(kind) = form.wanted {
            ui.label(theme::bold("Confirm type change"));
            ui.label(
                "Changing the type will result in a loss of inputted data. Do you wish to \
                 proceed?",
            );
            let mut answer = None;
            ui.horizontal(|ui| {
                for (name, is_yes) in [("Yes", true), ("Cancel", false)] {
                    if theme::button(ui, name, is_yes, true).clicked() {
                        answer = Some(is_yes);
                    }
                }
            });
            if answer.is_some() {
                form.wanted = None;
            }
            self.preset = Some(form);
            if answer == Some(true) {
                self.set_kind(kind);
            }
            return;
        }
        ui.add_space(4.0);
        theme::tabs(ui, &mut form.tab, &["Preset", "Base", "Sugar", "Phosphate"]);
        ui.add_space(4.0);
        match form.tab {
            0 => {
                let mut code = form.nucleotide.code.clone();
                let is_right = !code.trim().is_empty() || !self.is_tried;
                grid(ui, "preset", |ui| field(ui, "Code", &mut code, is_right));
                if code != form.nucleotide.code {
                    form.nucleotide.name(&code);
                }
                self.points(ui, None);
            }
            tab => self.part_fields(ui, &mut form, tab - 1),
        }
        form.nucleotide.follow(&self.draft);
        self.preset = Some(form);
    }

    fn part_fields(&mut self, ui: &mut Ui, form: &mut PresetForm, part: usize) {
        let name = PARTS[part];
        let color =
            if self.is_tried && form.nucleotide.lacks(part) { theme::ERROR } else { theme::TEXT };
        ui.colored_label(color, format!("Select all atoms that form the {name}."));
        let can = Nucleotide::can_mark(&self.draft, &form.selected);
        if theme::button(ui, &format!("Mark as {name}"), true, can).clicked() && can {
            let atoms = std::mem::take(&mut form.selected);
            form.nucleotide.mark(&self.draft, part, atoms);
        }
        ui.add_space(4.0);
        let one = &mut form.nucleotide.parts[part];
        grid(ui, "part", |ui| {
            let was = one.about.code.clone();
            field(ui, "Code", &mut one.about.code, true);
            one.is_own_code |= was != one.about.code;
            field(ui, "Name", &mut one.about.name, true);
            if part == BASE {
                let mut names = vec![String::new()];
                names.extend(BASES.chars().map(String::from));
                let mut at = names.iter().position(|n| *n == one.about.analog).unwrap_or(0);
                combo(ui, "Natural analog", &mut at, &names);
                one.about.analog = names.swap_remove(at);
            }
            field(ui, "HELM alias", &mut one.about.helm, true);
        });
        ui.add_space(4.0);
        let atoms = form.nucleotide.atoms(&self.draft, part);
        self.points(ui, Some(&atoms));
        for (number, leaving) in form.nucleotide.inner_points(&self.draft, part) {
            ui.horizontal(|ui| {
                ui.label(format!("R{number}")).on_hover_text(
                    "Attachment point numbers of internal attachment points determined by the \
                     phosphate position switcher.",
                );
                let mut at = usize::from(leaving != "H");
                let names = ["H", "OH"];
                egui::ComboBox::from_id_salt(("leaving", part, number)).width(60.0).show_index(
                    ui,
                    &mut at,
                    names.len(),
                    |i| names[i],
                );
                let label = ["H", "O"][at];
                if label != leaving {
                    form.nucleotide.set_leaving(part, number, label);
                }
                ui.label("leaves");
            });
        }
        if part == PHOSPHATE {
            ui.horizontal(|ui| {
                ui.label("Position");
                let is_left = form.nucleotide.is_left;
                if theme::radio(ui, is_left, "5'-left").clicked() {
                    form.nucleotide.is_left = true;
                }
                ui.add_space(8.0);
                if theme::radio(ui, !is_left, "3'-right").clicked() {
                    form.nucleotide.is_left = false;
                }
            });
        }
        ui.allocate_space(vec2(0.0, 2.0));
    }

    /// Whether it could be saved.
    pub(super) fn save_preset(&self, app: &mut Ketcher) -> bool {
        let Some(form) = &self.preset else { return false };
        if !form.nucleotide.problems(&self.draft, &app.library).is_empty() {
            return false;
        }
        let mut library = app.library.clone();
        self.put(app, |s| {
            form.nucleotide.save(&self.draft, &mut library, s);
        });
        app.library = library;
        app.worker.set_monomers(app.library.text());
        true
    }
}
