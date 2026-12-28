//! The Create Monomer dialog.

use std::collections::BTreeSet;

use egui::{Color32, Context, Stroke, vec2};
use ketcher_core::create::{About, Draft, MOST_MODIFICATIONS, Opened, POINTS};
use ketcher_core::edit::Selection;
use ketcher_core::geom::{Rect, v2};
use ketcher_core::model::{Id, Struct};
use ketcher_core::monomers::{Class, Library};
use ketcher_core::scene::{Options, Scene};

use crate::app::Ketcher;
use crate::canvas::{self, View};
use crate::dialogs::{Answer, combo, field, grid, outlined, window};
use crate::theme;

mod preset;
use preset::PresetForm;

/// The place of the preset, which is not a class of monomers.
const PRESET: usize = 6;
const TYPES: [(&str, Option<Class>); 8] = [
    ("Select monomer type", None),
    ("Amino acid", Some(Class::Peptide)),
    ("Sugar", Some(Class::Sugar)),
    ("Base", Some(Class::Base)),
    ("Phosphate", Some(Class::Phosphate)),
    ("Nucleotide (monomer)", Some(Class::Nucleotide)),
    ("Nucleotide (preset)", None),
    ("CHEM", Some(Class::Chem)),
];
const PEPTIDES: &str = "ACDEFGHIKLMNOPQRSTUVWY";
const BASES: &str = "ACGTU";

pub struct CreateForm {
    pub draft: Draft,
    pub about: About,
    /// Say what is wrong only after the first try.
    is_tried: bool,
    /// The monomers on the canvas that are being changed, if any.
    instances: BTreeSet<Id>,
    /// What there is besides, when it is to be a nucleotide preset.
    pub preset: Option<PresetForm>,
    /// The monomers the new one is made from, turned into atoms.
    opened: Option<Opened>,
}

impl CreateForm {
    pub fn new(draft: Draft) -> CreateForm {
        CreateForm {
            draft,
            about: About::default(),
            is_tried: false,
            instances: BTreeSet::new(),
            preset: None,
            opened: None,
        }
    }

    /// One monomer out of several, and of atoms with them.
    pub fn of_several(s: &Struct, chosen: &Selection) -> Option<CreateForm> {
        let opened = s.open_monomers(chosen)?;
        let draft = Draft::new(&opened.doc, &opened.chosen)?;
        Some(CreateForm { opened: Some(opened), ..CreateForm::new(draft) })
    }

    /// Change the document: where the atoms are, or where the monomers were.
    fn put(&self, app: &mut Ketcher, make: impl FnOnce(&mut Struct)) {
        app.editor.edit(|s| match &self.opened {
            Some(opened) => opened.finish(s, make),
            None => make(s),
        });
        app.editor.selection.clear();
    }

    /// Change monomers on the canvas: they become a new monomer, for which
    /// Ketcher proposes the old names with "_Copy".
    pub fn of_instances(s: &Struct, first: Id, instances: BTreeSet<Id>) -> Option<CreateForm> {
        let (mut draft, mut about) = Draft::of_template("", s.template_of(first)?)?;
        draft.editing = None;
        if about.name.is_empty() {
            about.name = about.code.clone();
        }
        about.modifications.clear();
        for text in [&mut about.code, &mut about.name, &mut about.helm, &mut about.biln] {
            if !text.is_empty() {
                text.push_str("_Copy");
            }
        }
        Some(CreateForm { draft, about, is_tried: false, instances, preset: None, opened: None })
    }

    pub fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
        let title = if self.draft.editing.is_some() || !self.instances.is_empty() {
            "Edit Monomer"
        } else {
            "Create Monomer"
        };
        let answer = window(ctx, title, 700.0, &["Submit", "Discard"], true, |ui| {
            ui.horizontal_top(|ui| {
                self.picture(ui, app);
                ui.vertical(|ui| {
                    ui.set_width(280.0);
                    let mut kind = TYPES.iter().position(|t| t.1 == self.about.class).unwrap_or(0);
                    if self.preset.is_some() {
                        kind = PRESET;
                    }
                    self.kind(ui, kind);
                    if self.preset.is_some() {
                        self.preset_fields(ui);
                        return;
                    }
                    self.fields(ui);
                    self.modifications(ui, &app.library);
                    ui.add_space(4.0);
                    self.points(ui, None);
                });
            });
            if let Some(form) = &self.preset {
                for p in form.problems(&self.draft, &app.library, self.is_tried) {
                    ui.colored_label(theme::ERROR, p);
                }
                return Answer::Stay;
            }
            // Being of no use to presets comes before everything else.
            let lost = self.draft.preset_problem(&self.about, &app.library);
            if self.is_tried {
                let problems = self.draft.problems(&self.about, &app.library);
                for p in lost.as_deref().map_or(problems, |lost| vec![lost]) {
                    ui.colored_label(theme::ERROR, p);
                }
            }
            if let Some(text) = self.about.class.and_then(|c| self.draft.warning(c)) {
                ui.colored_label(Color32::from_rgb(170, 80, 0), text);
            }
            Answer::Stay
        });
        if answer != Answer::Apply {
            return answer == Answer::Stay;
        }
        self.is_tried = true;
        if self.preset.is_some() {
            return !self.save_preset(app);
        }
        if !self.draft.problems(&self.about, &app.library).is_empty()
            || self.draft.preset_problem(&self.about, &app.library).is_some()
        {
            return true;
        }
        // One that is being changed takes the place of the old one, wherever
        // it already stands; a new one is put where its atoms were.
        if let Some(old) = self.draft.editing.clone() {
            let changed = self.draft.changed_template(&self.about, &app.library);
            let Some((key, template)) = changed else { return true };
            app.library.add_own(&key, template.clone());
            app.worker.set_monomers(app.library.text());
            app.editor.edit(|s| s.replace_template(&old, &key, &template));
            return false;
        }
        let Some((key, template)) = self.draft.template(&self.about) else { return true };
        app.library.add_own(&key, template.clone());
        app.worker.set_monomers(app.library.text());
        if !self.instances.is_empty() {
            app.editor.edit(|s| s.use_template(&self.instances, &key, &template));
            return false;
        }
        self.put(app, |s| {
            self.draft.replace(s, &key, &template);
        });
        false
    }

    /// The structure, in which atoms can be clicked.
    fn picture(&mut self, ui: &mut egui::Ui, app: &mut Ketcher) {
        let (rect, r) = ui.allocate_exact_size(vec2(376.0, 330.0), egui::Sense::click_and_drag());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Structure"));
        let line = Stroke::new(1.0, theme::LINE);
        ui.painter().rect(rect, 4.0, Color32::WHITE, line, egui::StrokeKind::Inside);
        let options = Options { stereo_flags: false, ..Options::default() };
        let scene = Scene::new(&self.draft.part, &options);
        let bounds = scene.bounds().unwrap_or(Rect::centered(v2(0.0, 0.0), 1.0, 1.0));
        let view = View::fit(bounds.expand(24.0, 24.0), rect.shrink(8.0), 1.5);
        let painter = ui.painter_at(rect);
        let spot = |id| view.pos(self.draft.part.pos(id) * options.scale);
        let near = r.hover_pos().and_then(|p| {
            let ids = self.draft.part.atoms.ids();
            let all = ids.map(|id| (id, spot(id).distance(p)));
            all.min_by(|a, b| a.1.total_cmp(&b.1)).filter(|a| a.1 < 18.0 * view.scale)
        });
        let radius = 13.0 * view.scale;
        if let Some(form) = &mut self.preset {
            form.paint(&painter, &self.draft, &spot, radius, self.is_tried);
        }
        for p in &self.draft.points {
            painter.circle_filled(spot(p.leaving), radius, Color32::from_rgb(0xc5, 0xe3, 0xe6));
        }
        if let Some((id, _)) = near {
            painter.circle_stroke(spot(id), radius, Stroke::new(1.5, theme::PRIMARY));
        }
        canvas::paint(&painter, &view, &scene, &self.draft.part, &mut app.pictures, 1.0);
        for p in &self.draft.points {
            let away = (spot(p.leaving) - spot(p.atom)).normalized() * (radius + 9.0);
            let font = egui::FontId::new(12.0, egui::FontFamily::Name("canvas-bold".into()));
            let (at, text) = (spot(p.leaving) + away, format!("R{}", p.number));
            painter.text(at, egui::Align2::CENTER_CENTER, text, font, theme::PRIMARY);
        }
        let near = near.map(|n| n.0);
        if let Some(form) = &mut self.preset
            && form.tab > 0
        {
            form.select(ui, &r, &self.draft, &spot, near);
            return;
        }
        if r.clicked()
            && let Some(id) = near
        {
            self.draft.toggle(id);
            if let Some(form) = &mut self.preset {
                form.nucleotide.follow(&self.draft);
            }
        }
    }

    /// The choice of the type, which is asked about before a preset is lost.
    fn kind(&mut self, ui: &mut egui::Ui, now: usize) {
        let is_new = self.draft.editing.is_none() && self.instances.is_empty();
        let shown = |i: &usize| is_new || *i != PRESET;
        let list: Vec<usize> = (0..TYPES.len()).filter(shown).collect();
        let names: Vec<&str> = list.iter().map(|i| TYPES[*i].0).collect();
        let mut at = list.iter().position(|i| *i == now).unwrap_or(0);
        grid(ui, "type", |ui| combo(ui, "Type", &mut at, &names));
        let wanted = list[at];
        if wanted == now {
            return;
        }
        match &mut self.preset {
            Some(form) => form.wanted = Some(wanted),
            None => self.set_kind(wanted),
        }
    }

    pub fn set_kind(&mut self, kind: usize) {
        let was_preset = self.preset.is_some();
        self.preset = (kind == PRESET).then(PresetForm::default);
        if was_preset || self.preset.is_some() {
            self.about = About::default();
            self.is_tried = false;
        }
        self.about.class = TYPES[kind].1;
        self.about.analog.clear();
        if let Some(form) = &mut self.preset {
            form.nucleotide.follow(&self.draft);
        }
    }

    fn fields(&mut self, ui: &mut egui::Ui) {
        grid(ui, "create", |ui| {
            let tried = self.is_tried;
            let has_code = !self.about.code.trim().is_empty();
            field(ui, "Code", &mut self.about.code, has_code || !tried);
            field(ui, "Name", &mut self.about.name, true);
            if self.about.needs_analog() {
                let peptide = self.about.class == Some(Class::Peptide);
                let letters = if peptide { PEPTIDES } else { BASES };
                let mut names = vec![String::new()];
                names.extend(letters.chars().map(String::from));
                let mut at = names.iter().position(|n| *n == self.about.analog).unwrap_or(0);
                combo(ui, "Natural analog", &mut at, &names);
                self.about.analog = names.swap_remove(at);
            }
            match self.about.class {
                Some(Class::Nucleotide) | None => self.about.helm.clear(),
                _ => field(ui, "HELM alias", &mut self.about.helm, true),
            }
            match self.about.class {
                Some(Class::Peptide | Class::Chem) => {
                    field(ui, "BILN alias", &mut self.about.biln, true);
                }
                _ => self.about.biln.clear(),
            }
        });
    }

    /// What was changed from the natural monomer: free text, with the ones
    /// the library already uses offered.
    fn modifications(&mut self, ui: &mut egui::Ui, library: &Library) {
        ui.add_space(4.0);
        ui.label(theme::bold("Modification types"));
        let known = library.modification_types();
        let mut drop = None;
        for (i, kind) in self.about.modifications.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let right = !kind.trim().is_empty() || !self.is_tried;
                outlined(ui, right, |ui| {
                    ui.add(theme::line(kind).desired_width(188.0));
                });
                egui::ComboBox::from_id_salt(("modification", i))
                    .width(20.0)
                    .selected_text("")
                    .show_ui(ui, |ui| {
                        for one in &known {
                            if ui.selectable_label(one == kind, one).clicked() {
                                *kind = one.clone();
                            }
                        }
                    });
                if theme::icon_button(ui, "delete", "Remove this modification type", false)
                    .clicked()
                {
                    drop = Some(i);
                }
            });
        }
        if let Some(i) = drop {
            self.about.modifications.remove(i);
        }
        let room = self.about.modifications.len() < MOST_MODIFICATIONS;
        if theme::button(ui, "Add modification type", false, room).clicked() && room {
            self.about.modifications.push(String::new());
        }
    }

    /// The list of attachment points, or of those at some atoms.
    fn points(&mut self, ui: &mut egui::Ui, only: Option<&BTreeSet<Id>>) {
        ui.label(theme::bold("Attachment points"));
        let names: Vec<String> = (1..=POINTS).map(|n| format!("R{n}")).collect();
        let mut change = None;
        for (i, p) in self.draft.points.iter().enumerate() {
            if only.is_some_and(|only| !only.contains(&p.atom)) {
                continue;
            }
            ui.horizontal(|ui| {
                let mut at = usize::from(p.number) - 1;
                egui::ComboBox::from_id_salt(("point", i)).width(60.0).show_index(
                    ui,
                    &mut at,
                    names.len(),
                    |i| names[i].clone(),
                );
                let label = |id| self.draft.part.atoms.get(id).map_or("", |a| a.label.as_str());
                let leaving = if label(p.leaving) == "O" { "OH" } else { label(p.leaving) };
                ui.label(format!("at {}, {leaving} leaves", label(p.atom)));
                if ui.small_button("\u{d7}").on_hover_text("Remove attachment point").clicked() {
                    change = Some((i, None));
                } else if at + 1 != usize::from(p.number) {
                    change = Some((i, Some(at as u8 + 1)));
                }
            });
        }
        match change {
            Some((i, None)) => self.draft.remove(i),
            Some((i, Some(n))) => self.draft.renumber(i, n),
            None => {}
        }
        if only.is_some() {
            return;
        }
        let text = "Click an atom to attach there. It loses a hydrogen or leaves itself; click \
                    again for the other way.";
        ui.colored_label(theme::GRAY, text);
    }
}
