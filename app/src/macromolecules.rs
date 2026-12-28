//! Macromolecules mode: the switch, the monomer library and its tools.

use std::collections::BTreeSet;
use std::rc::Rc;

use egui::{Color32, Rect, Sense, Stroke, Ui, vec2};
use ketcher_core::create::Draft;
use ketcher_core::editor::Tool;
use ketcher_core::model::Id;
use ketcher_core::monomers::{Class, Entry, Kind, Library, Preset};
use ketcher_core::scene::monomer_colors;
use ketcher_core::strands::{Node, Sort};

use crate::app::{Ketcher, chevron};
use crate::canvas;
use crate::chains::ChainChange;
use crate::create::CreateForm;
use crate::dialogs::{Agreed, Dialog};
use crate::theme;

pub const WIDTH: f32 = 262.0;

/// A stand-in kind, to color the icon of a slot.
fn kind_of(class: Class) -> Kind {
    Kind {
        class,
        name: String::new(),
        points: Vec::new(),
        analog: String::new(),
        is_modified: false,
        is_unresolved: false,
        choices: 0,
        label: None,
    }
}
const TABS: [&str; 4] = ["\u{2605}", "Peptides", "RNA", "CHEM"];
const BACK: Color32 = Color32::from_rgb(0xe1, 0xe5, 0xea);
const PRESET: Color32 = Color32::from_rgb(0xfa, 0xa5, 0x00);

/// The RNA builder: the parts of a preset being put together.
#[derive(Default)]
pub struct Rna {
    pub editing: bool,
    /// Keys of the sugar, the base and the phosphate.
    pub parts: [Option<String>; 3],
    /// Which of the three is being chosen.
    pub slot: usize,
    pub name: String,
    /// The name was typed, so it is left alone.
    renamed: bool,
    /// Whether the phosphate is to go to the left, once someone has said.
    side: Option<bool>,
    /// Key of the preset being changed, if it is not a new one.
    replaces: Option<String>,
    /// Letters of a sequence being changed, instead of a preset, and what
    /// their parts are called.
    letters: Option<(Vec<Node>, [String; 3])>,
}

impl Rna {
    fn of(p: Preset, replaces: Option<String>) -> Rna {
        let side = p.parts[2].is_some().then_some(p.is_left);
        Rna { editing: true, parts: p.parts, name: p.name, side, replaces, ..Rna::default() }
    }

    /// Where the phosphate goes, if that is settled.
    fn is_left(&self, library: &Library) -> Option<bool> {
        match library.phosphate_sides(&self.parts) {
            _ if self.parts[2].is_none() => Some(false),
            [true, true] => self.side,
            [true, false] => Some(true),
            [false, true] => Some(false),
            [false, false] => None,
        }
    }

    fn is_ready(&self, library: &Library) -> bool {
        if self.letters.is_some() {
            return self.parts.iter().any(Option::is_some);
        }
        let [sugar, base, phosphate] = self.parts.each_ref().map(Option::is_some);
        let is_named = !self.name.trim().is_empty();
        sugar && (base || phosphate) && is_named && self.is_left(library).is_some()
    }
}

const SLOTS: [(&str, &str, Class); 3] = [
    ("sugar", "Sugar", Class::Sugar),
    ("base", "Base", Class::Base),
    ("phosphate", "Phosphate", Class::Phosphate),
];

/// State of the library beside the canvas.
pub struct Panel {
    search: String,
    pub tab: usize,
    is_hidden: bool,
    /// 0 flex, 1 snake, 2 sequence.
    pub layout: usize,
    /// Section of the RNA tab that is open.
    section: usize,
    /// Keys of the favorites.
    pub favorites: BTreeSet<String>,
    /// How long rows are in the snake and in the sequence layout; 0 in the
    /// first is as many as fit the canvas.
    pub rows: [usize; 2],
    /// Which presets to show: phosphate on the left, on the right, or none.
    pub phosphates: [bool; 3],
    card_width: f32,
    /// The one in hand.
    chosen: Option<String>,
    pub rna: Rna,
}

impl Default for Panel {
    fn default() -> Panel {
        Panel {
            search: String::new(),
            tab: 1,
            is_hidden: false,
            layout: 0,
            section: 0,
            favorites: BTreeSet::new(),
            rows: [0, ketcher_core::scene::LINE],
            phosphates: [false; 3],
            card_width: 71.0,
            chosen: None,
            rna: Rna::default(),
        }
    }
}

const SECTIONS: [&str; 5] = ["Presets", "Sugars", "Bases", "Phosphates", "Nucleotides"];

/// Tab of an entry, and its section there.
fn place(e: &Entry) -> (usize, usize) {
    match e.kind.class {
        _ if e.is_preset => (2, 0),
        Class::Peptide => (1, 0),
        Class::Sugar => (2, 1),
        Class::Base => (2, 2),
        Class::Phosphate => (2, 3),
        Class::Nucleotide => (2, 4),
        Class::Chem => (3, 0),
    }
}

/// The small button that hides the library or brings it back.
fn fold(ui: &mut Ui, sign: &str, name: &str) -> egui::Response {
    let r = ui.add(egui::Button::new(sign).min_size(vec2(28.0, 24.0)));
    let kind = egui::WidgetType::Button;
    r.widget_info(|| egui::WidgetInfo::labeled(kind, true, name));
    r.on_hover_text(name)
}

/// What a card did.
enum Use {
    Take,
    Append,
    Favor,
    /// Open one of the user's own to change it.
    Edit,
    /// Open a copy of a preset to change it.
    Duplicate,
    Delete,
}

/// What the RNA builder's buttons did.
enum Build {
    Start,
    Cancel,
    Save,
}

impl Ketcher {
    pub fn set_macro(&mut self, ctx: &egui::Context, on: bool) {
        self.is_macro = on;
        self.editor.options.snake = self.is_snake();
        self.editor.options.sequence = self.is_sequence();
        self.editor.options.line = self.panel.rows[1];
        self.editor.refresh();
        self.panel.chosen = None;
        self.editor.cancel();
        self.run(ctx, "select-rectangle");
    }

    pub fn mode_menu(&mut self, ui: &mut Ui) {
        const MODES: [(&str, &str); 2] =
            [("molecules-mode", "Molecules"), ("macromolecules-mode", "Macromolecules")];
        let (icon, name) = MODES[usize::from(self.is_macro)];
        let (rect, r) = ui.allocate_exact_size(vec2(150.0, 28.0), Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Mode"));
        let ink = if r.hovered() { theme::PRIMARY_HOVER } else { theme::TEXT };
        let box_of =
            |x: f32| Rect::from_center_size(rect.left_center() + vec2(x, 0.0), vec2(20.0, 20.0));
        theme::paint_icon(ui, icon, box_of(14.0), ink);
        let left = egui::Align2::LEFT_CENTER;
        let font = egui::FontId::new(13.0, egui::FontFamily::Name("canvas-bold".into()));
        ui.painter().text(rect.left_center() + vec2(29.0, 0.0), left, name, font, ink);
        chevron(ui, rect.right_center() - vec2(10.0, 0.0), false, ink);
        let ctx = ui.ctx().clone();
        egui::Popup::menu(&r).show(|ui| {
            ui.set_width(150.0);
            for (i, (_, name)) in MODES.iter().enumerate() {
                let on = (i == 1) == self.is_macro;
                if ui.selectable_label(on, format!("{name} mode")).clicked() && !on {
                    self.set_macro(&ctx, i == 1);
                }
            }
        });
    }

    pub fn is_snake(&self) -> bool {
        self.is_macro && self.panel.layout > 0
    }

    /// Lay the chains out in rows that fit the canvas.
    pub fn arrange(&mut self) {
        if self.editor.doc.monomers.is_empty() {
            return;
        }
        let per_row = self.per_row();
        self.editor.edit(|s| s.arrange_in_rows(per_row));
        self.center_soon = true;
    }

    pub fn per_row(&self) -> usize {
        if self.panel.rows[0] > 0 {
            return self.panel.rows[0];
        }
        ((self.canvas_width() / 60.0) as usize).saturating_sub(2).max(1)
    }

    /// Three buttons for how chains are laid out.
    pub fn layout_buttons(&mut self, ui: &mut Ui) {
        let now = self.panel.layout;
        for (at, (icon, name)) in [
            ("flex-layout-mode", "Flex layout"),
            ("snake-layout-mode", "Snake layout"),
            ("sequence-layout-mode", "Sequence layout"),
        ]
        .into_iter()
        .enumerate()
        {
            if theme::icon_button(ui, icon, name, now == at).clicked() {
                self.panel.layout = at;
                self.editor.options.snake = at > 0;
                self.editor.options.sequence = at == 2;
                self.editor.cancel();
                self.editor.selection.clear();
                self.editor.refresh();
                if at > 0 {
                    self.arrange();
                }
                self.center_soon = true;
            }
        }
    }

    pub fn library_width(&self) -> f32 {
        if self.panel.is_hidden { 58.0 } else { WIDTH }
    }

    pub fn library_panel(&mut self, ui: &mut Ui) {
        if self.panel.is_hidden {
            let r = fold(ui, "\u{ab}", "Show library");
            if r.clicked() {
                self.panel.is_hidden = false;
            }
            return;
        }
        let mut used = None;
        theme::group(egui::Margin::same(0)).show(ui, |ui| {
            ui.set_min_size(ui.available_size() - vec2(0.0, 6.0));
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let field = theme::line(&mut self.panel.search);
                    let field = field.hint_text("Search by name...").background_color(theme::LIGHT);
                    ui.add(field.desired_width(ui.available_width() - 36.0));
                    let r = fold(ui, "\u{bb}", "Hide library");
                    self.panel.is_hidden = r.clicked();
                });
            });
            theme::tabs(ui, &mut self.panel.tab, &TABS);
            let mut built = None;
            if self.panel.tab == 2 {
                built = self.panel.rna_builder(ui, &self.library);
            }
            match built {
                Some(Build::Start) => {
                    self.panel.rna.editing = true;
                    self.panel.section = 1;
                }
                Some(Build::Cancel) => self.panel.rna = Rna::default(),
                Some(Build::Save) => self.save_preset(),
                None => {}
            }
            egui::Frame::new().fill(BACK).inner_margin(8.0).show(ui, |ui| {
                let scroll = egui::ScrollArea::vertical().id_salt(self.panel.tab);
                scroll.auto_shrink(false).show(ui, |ui| used = self.panel.cards(ui, &self.library));
            });
        });
        let Some((i, how)) = used else { return };
        let entry = &self.library.entries[i];
        let key = entry.key.clone();
        // While the builder is open, a card fills the slot it belongs to.
        if self.panel.rna.editing && matches!(how, Use::Take) {
            let slot = SLOTS.iter().position(|s| s.2 == entry.kind.class);
            if let Some(slot) = slot {
                if let Some(why) = self.cannot_use(entry) {
                    return self.say_rna(why);
                }
                self.panel.rna.parts[slot] = Some(key);
                self.panel.rna.slot = slot;
                if !self.panel.rna.renamed && self.panel.rna.letters.is_none() {
                    let parts = self.panel.rna.parts.clone();
                    self.panel.rna.name =
                        self.library.preset_name(parts.each_ref().map(|p| p.as_deref()));
                }
                return;
            }
        }
        match how {
            Use::Edit | Use::Duplicate if entry.is_preset => {
                let Some(mut preset) = self.library.preset(&key) else { return };
                let is_copy = matches!(how, Use::Duplicate);
                while is_copy && self.library.has_preset(&preset.name) {
                    preset.name += "_Copy";
                }
                self.panel.rna = Rna::of(preset, (!is_copy).then_some(key));
                self.panel.tab = 2;
                self.panel.section = 1;
            }
            Use::Delete => {
                let text = format!(
                    "You are about to delete \"{}\" RNA preset. This operation cannot be undone.",
                    entry.alias
                );
                let change = Agreed::DeletePreset(key);
                self.dialog =
                    Some(Dialog::Confirm { title: "Delete RNA Preset".into(), text, change });
            }
            Use::Duplicate => {}
            Use::Edit => {
                let Some(template) = self.library.template(&key).cloned() else { return };
                let Some((draft, about)) = Draft::of_template(&key, &template) else {
                    let text = "This monomer cannot be opened to be changed.";
                    return self.say("Edit Monomer", text);
                };
                let mut form = CreateForm::new(draft);
                form.about = about;
                self.dialog = Some(Dialog::Create(Box::new(form)));
            }
            Use::Favor => {
                if !self.panel.favorites.remove(&key) {
                    self.panel.favorites.insert(key);
                }
            }
            Use::Take | Use::Append if self.is_sequence() => {
                let entry = entry.clone();
                self.use_in_sequence(&entry);
            }
            Use::Take => {
                let piece = self.library.piece(entry);
                self.panel.chosen = Some(key);
                self.active = "monomer".into();
                self.choose(Tool::Monomer(Rc::new(piece)));
            }
            Use::Append => {
                let piece = self.library.piece(entry);
                let is_first = self.editor.doc.is_empty();
                let rows = self.is_snake().then(|| self.per_row());
                self.editor.edit(|s| {
                    s.append(&piece, None);
                    if let Some(n) = rows {
                        s.arrange_in_rows(n);
                    }
                });
                if is_first {
                    self.center_soon = true;
                }
            }
        }
    }

    /// Open the letters of a sequence in the builder.
    pub fn modify_letters(&mut self, nodes: Vec<Node>) {
        let doc = &self.editor.doc;
        let alias = |id: Option<Id>| {
            id.and_then(|id| doc.monomers.get(id)).map_or(String::new(), |m| m.alias.clone())
        };
        let mut names: [BTreeSet<String>; 3] = Default::default();
        for (i, n) in nodes.iter().enumerate() {
            if n.is_nucleic() {
                names[0].insert(alias(Some(n.first)));
                names[1].insert(alias(n.base));
            }
            let leads = n.sort == Sort::Nucleoside
                && nodes.get(i + 1).is_some_and(|n| n.sort == Sort::Phosphate);
            if !leads {
                let bare = n.sort == Sort::Nucleoside;
                names[2].insert(alias((!bare).then_some(n.last)));
            }
        }
        let names = names.map(|n| match n.len() {
            0 | 1 => n.into_iter().next().unwrap_or_default(),
            _ => "[multiple]".into(),
        });
        let count = nodes.iter().filter(|n| n.is_nucleic()).count();
        let name = match count {
            1 => format!("{}({}){}", names[0], names[1], names[2]),
            n => format!("{n} nucleotides"),
        };
        let letters = Some((nodes, names));
        self.panel.rna = Rna { editing: true, name, letters, ..Rna::default() };
        self.panel.is_hidden = false;
        self.panel.tab = 2;
        self.panel.section = 1;
    }

    /// Why a monomer cannot go in the letters being changed.
    fn cannot_use(&self, entry: &Entry) -> Option<&'static str> {
        let (nodes, _) = self.panel.rna.letters.as_ref()?;
        let doc = &self.editor.doc;
        let ids = nodes.iter().map(|n| n.first).collect();
        if entry.kind.class == Class::Base
            && self.sequencing.in_sync
            && doc.letters_of(&ids).has_pairs
        {
            return Some(
                "Modification of bases is disabled in sync mode when both the sense and \
                 antisense strands are selected. Go to non-sync mode for base modification.",
            );
        }
        let fits = doc.part_fits(nodes, entry);
        (!fits).then_some("This monomer lacks attachment points that are in use.")
    }

    fn update_letters(&mut self) {
        let Some((nodes, _)) = &self.panel.rna.letters else { return };
        let parts = self.panel.rna.parts.clone();
        let count = nodes.iter().filter(|n| n.is_nucleic()).count();
        let across = if self.sequencing.in_sync {
            self.editor.doc.mirrored(nodes, parts[1].as_deref(), &self.library)
        } else {
            0
        };
        let text = match across {
            0 => format!("You are going to modify {count} nucleotides. Are you sure?"),
            n => format!(
                "You are going to modify {count} nucleotides, and that will change {n} \
                 additional nucleotides. Are you sure?"
            ),
        };
        let in_sync = self.sequencing.in_sync;
        let change = ChainChange::Rebuild { letters: nodes.clone(), parts, in_sync };
        let ask = (count > 1 || across > 0).then_some(("Update sequence", text.as_str()));
        self.change_or_ask(ask, change);
    }

    fn save_preset(&mut self) {
        if self.panel.rna.letters.is_some() {
            return self.update_letters();
        }
        let rna = &self.panel.rna;
        let Some(is_left) = rna.is_left(&self.library) else { return };
        let preset = Preset { name: rna.name.trim().into(), parts: rna.parts.clone(), is_left };
        let (name, old) = (&preset.name, rna.replaces.clone());
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_*".contains(c);
        if rna.renamed && !name.chars().all(is_plain) {
            return self.say_rna(
                "The preset code must consist only of uppercase and lowercase letters, numbers, \
                 hyphens (-), underscores (_), and asterisks (*).",
            );
        }
        let same =
            old.as_ref().and_then(|k| self.library.preset(k)).is_some_and(|p| p.name == *name);
        if !same && self.library.has_preset(name) {
            let text =
                format!("Preset with name \"{name}\" already exists. Please choose another name.");
            return self.say_rna(&text);
        }
        if let Some(old) = &old {
            self.library.forget_own(old);
        }
        let key = self.library.add_preset(&preset);
        if old.is_some_and(|old| self.panel.favorites.remove(&old)) {
            self.panel.favorites.insert(key);
        }
        self.library_changed();
    }

    pub(crate) fn delete_preset(&mut self, key: &str) {
        self.library.forget_own(key);
        self.panel.favorites.remove(key);
        self.library_changed();
    }

    fn library_changed(&mut self) {
        self.worker.set_monomers(self.library.text());
        self.panel.rna = Rna::default();
        self.panel.section = 0;
    }

    fn say_rna(&mut self, text: &str) {
        self.dialog = Some(crate::dialogs::Dialog::message("RNA Builder", text.to_string()));
    }

    pub fn chosen_monomer_is_stale(&mut self) {
        if !matches!(self.editor.tool, Tool::Monomer(_)) {
            self.panel.chosen = None;
        }
    }
}

impl Panel {
    /// The builder above the RNA tab: the three parts, a name, and the
    /// buttons that keep it or let it go.
    fn rna_builder(&mut self, ui: &mut Ui, library: &Library) -> Option<Build> {
        let mut done = None;
        egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
            if !self.rna.editing {
                let r = theme::button(ui, "New Preset", false, true);
                if r.clicked() {
                    done = Some(Build::Start);
                }
                return;
            }
            if self.rna.letters.is_some() {
                ui.label(theme::bold(&self.rna.name));
            } else {
                let field = theme::line(&mut self.rna.name).hint_text("Name your structure");
                if ui.add(field.desired_width(ui.available_width())).changed() {
                    self.rna.renamed = true;
                }
            }
            for (at, (icon, name, class)) in SLOTS.iter().enumerate() {
                let chosen = self.rna.parts[at]
                    .as_ref()
                    .and_then(|k| library.entries.iter().find(|e| &e.key == k))
                    .map(|e| e.alias.clone())
                    .or_else(|| Some(self.rna.letters.as_ref()?.1[at].clone()))
                    .filter(|name| !name.is_empty());
                let (rect, r) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                let text = chosen.clone().unwrap_or_else(|| "Not selected".into());
                let on = self.rna.slot == at;
                r.widget_info(|| {
                    let label = format!("{name}: {text}");
                    egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, label)
                });
                let fill = if on { theme::LIGHT } else { Color32::WHITE };
                ui.painter().rect_filled(rect, 4.0, fill);
                let ink = if chosen.is_some() { theme::TEXT } else { theme::LINE_HOVER };
                let box_of =
                    Rect::from_center_size(rect.left_center() + vec2(16.0, 0.0), vec2(16.0, 16.0));
                theme::paint_icon(
                    ui,
                    icon,
                    box_of,
                    canvas::color(monomer_colors(&kind_of(*class)).0),
                );
                let font = egui::FontId::proportional(12.0);
                let left = egui::Align2::LEFT_CENTER;
                let p = ui.painter();
                p.text(
                    rect.left_center() + vec2(30.0, 0.0),
                    left,
                    *name,
                    font.clone(),
                    theme::TEXT,
                );
                p.text(
                    rect.right_center() - vec2(8.0, 0.0),
                    egui::Align2::RIGHT_CENTER,
                    text,
                    font,
                    ink,
                );
                if r.clicked() {
                    self.rna.slot = at;
                    self.section = at + 1;
                }
            }
            if self.rna.parts[2].is_some() && self.rna.letters.is_none() {
                let sides = library.phosphate_sides(&self.rna.parts);
                let now = self.rna.is_left(library);
                let names = ["Phosphate on the left", "Phosphate on the right"];
                let needs = [
                    "Sugar must have R1, and phosphate must have R2.",
                    "Sugar must have R2, and phosphate must have R1.",
                ];
                for (i, is_left) in [true, false].into_iter().enumerate() {
                    let r = ui.add_enabled_ui(sides[i], |ui| {
                        theme::radio(ui, now == Some(is_left), names[i])
                    });
                    if r.inner.on_disabled_hover_text(needs[i]).clicked() {
                        self.rna.side = Some(is_left);
                    }
                }
            }
            ui.horizontal(|ui| {
                if theme::button(ui, "Cancel", false, true).clicked() {
                    done = Some(Build::Cancel);
                }
                let ready = self.rna.is_ready(library);
                let name = match (&self.rna.letters, &self.rna.replaces) {
                    (Some(_), _) => "Update",
                    (_, Some(_)) => "Save",
                    _ => "Add to presets",
                };
                if theme::button(ui, name, true, ready).clicked() && ready {
                    done = Some(Build::Save);
                }
            });
        });
        done
    }

    fn cards(&mut self, ui: &mut Ui, library: &Library) -> Option<(usize, Use)> {
        self.card_width = ((ui.available_width() - 8.0) / 3.0).floor();
        let wanted = self.search.trim().to_lowercase();
        let all = library.entries.iter().enumerate();
        let found: Vec<(usize, &Entry)> = all
            .filter(|(_, e)| match self.tab {
                0 => self.favorites.contains(&e.key),
                t => place(e).0 == t,
            })
            .filter(|(_, e)| self.tab != 2 || self.has_phosphate(e, library))
            .filter(|(_, e)| {
                e.alias.to_lowercase().contains(&wanted)
                    || e.kind.name.to_lowercase().contains(&wanted)
            })
            .collect();
        if self.tab == 2 {
            self.phosphate_filter(ui);
        }
        if found.is_empty() {
            let text = if self.tab == 0 && wanted.is_empty() {
                "Click the star of a monomer to keep it here."
            } else {
                "Nothing found"
            };
            ui.label(text);
        }
        if self.tab != 2 {
            return self.groups(ui, &found, library);
        }
        let mut used = None;
        for (n, name) in SECTIONS.iter().enumerate() {
            let part: Vec<_> = found.iter().copied().filter(|(_, e)| place(e).1 == n).collect();
            if part.is_empty() {
                continue;
            }
            let open = self.section == n || !wanted.is_empty();
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
            let text = format!("{name} ({})", part.len());
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, open, &text)
            });
            ui.painter().rect_filled(rect, 4.0, Color32::WHITE);
            let at = rect.left_center();
            chevron(ui, at + vec2(12.0, 0.0), open, theme::TEXT);
            let font = egui::FontId::proportional(13.0);
            let left = egui::Align2::LEFT_CENTER;
            ui.painter().text(at + vec2(24.0, 0.0), left, text, font, theme::TEXT);
            if r.clicked() {
                self.section = if self.section == n { SECTIONS.len() } else { n };
            }
            if open {
                used = self.groups(ui, &part, library).or(used);
            }
        }
        used
    }

    /// Whether the filter lets a preset through; all on is the same as all off.
    fn has_phosphate(&self, e: &Entry, library: &Library) -> bool {
        let wanted = self.phosphates;
        if !e.is_preset || wanted == [wanted[0]; 3] {
            return true;
        }
        let Some(preset) = library.preset(&e.key) else { return true };
        match (&preset.parts[2], preset.is_left) {
            (None, _) => wanted[2],
            (Some(_), true) => wanted[0],
            (Some(_), false) => wanted[1],
        }
    }

    fn phosphate_filter(&mut self, ui: &mut Ui) {
        let count = self.phosphates.iter().filter(|on| **on).count();
        let title =
            if count > 0 { format!("Filter presets ({count})") } else { "Filter presets".into() };
        let button = egui::containers::menu::MenuButton::new(title);
        let stay = egui::PopupCloseBehavior::CloseOnClickOutside;
        let config = egui::containers::menu::MenuConfig::new().close_behavior(stay);
        button.config(config).ui(ui, |ui| {
            let names = ["5'-phosphate", "3'-phosphate", "No phosphate group"];
            for (on, name) in self.phosphates.iter_mut().zip(names) {
                ui.checkbox(on, name);
            }
            ui.separator();
            if ui.button("Reset all").clicked() {
                self.phosphates = [false; 3];
                ui.close();
            }
        });
    }

    /// Cards under the letter of the natural monomer they come from.
    fn groups(
        &self,
        ui: &mut Ui,
        found: &[(usize, &Entry)],
        library: &Library,
    ) -> Option<(usize, Use)> {
        let mut used = None;
        for part in found.chunk_by(|a, b| a.1.kind.analog == b.1.kind.analog) {
            let letter = &part[0].1.kind.analog;
            // Sugars and phosphates all come from one.
            if !letter.is_empty() && matches!(part[0].1.kind.class, Class::Peptide | Class::Base) {
                ui.label(letter);
            }
            for row in part.chunks(3) {
                ui.horizontal(|ui| {
                    for (i, e) in row {
                        if let Some(how) = self.card(ui, e, library.is_own(&e.key)) {
                            used = Some((*i, how));
                        }
                    }
                });
            }
        }
        used
    }

    fn card(&self, ui: &mut Ui, e: &Entry, own: bool) -> Option<Use> {
        let (rect, r) = ui.allocate_exact_size(vec2(self.card_width, 48.0), Sense::click());
        let on = self.chosen.as_ref() == Some(&e.key);
        r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &e.alias));
        if !ui.is_rect_visible(rect) {
            return None;
        }
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        p.rect_filled(rect, 4.0, Color32::WHITE);
        let strip = match e.kind.class {
            _ if e.is_preset => PRESET,
            Class::Chem => theme::TEXT,
            _ => canvas::color(monomer_colors(&e.kind).0),
        };
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), 8.0));
        let round = egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 };
        p.rect_filled(top, round, strip);
        if e.kind.choices > 0 {
            p.hline(rect.x_range(), top.bottom(), Stroke::new(1.0, theme::LINE));
        }
        let font = egui::FontId::proportional(12.0);
        let left = egui::Align2::LEFT_BOTTOM;
        p.text(rect.left_bottom() + vec2(6.0, -6.0), left, &e.alias, font, theme::TEXT);
        if on || r.hovered() {
            let line = if on {
                Stroke::new(2.0, theme::PRIMARY)
            } else {
                Stroke::new(1.0, theme::LINE_HOVER)
            };
            p.rect_stroke(rect, 4.0, line, egui::StrokeKind::Inside);
        }
        let is_kept = self.favorites.contains(&e.key);
        let star = Rect::from_center_size(rect.right_top() + vec2(-10.0, 17.0), vec2(16.0, 16.0));
        let s = ui.interact(star, r.id.with("star"), Sense::click());
        s.widget_info(|| {
            let name = format!("Favorite {}", e.alias);
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, is_kept, name)
        });
        if is_kept || r.hovered() || s.hovered() {
            let ink = if is_kept { PRESET } else { theme::LINE_HOVER };
            let font = egui::FontId::proportional(13.0);
            ui.painter().text(star.center(), egui::Align2::CENTER_CENTER, "\u{2605}", font, ink);
        }
        if s.clicked() {
            return Some(Use::Favor);
        }
        let mut asked = None;
        if e.is_preset {
            r.clone().context_menu(|ui| {
                if ui.button("Duplicate and Edit...").clicked() {
                    asked = Some(Use::Duplicate);
                }
                if ui.add_enabled(own, egui::Button::new("Edit...")).clicked() {
                    asked = Some(Use::Edit);
                }
                if ui.add_enabled(own, egui::Button::new("Delete Preset")).clicked() {
                    asked = Some(Use::Delete);
                }
            });
        } else if own {
            r.clone().context_menu(|ui| {
                if ui.button("Edit Monomer...").clicked() {
                    asked = Some(Use::Edit);
                }
            });
        }
        if asked.is_some() {
            return asked;
        }
        let tip = format!("{}\nDouble-click to add it to the end of the chain", e.kind.name);
        let r = r.on_hover_text(tip);
        if r.double_clicked() {
            return Some(Use::Append);
        }
        r.clicked().then_some(Use::Take)
    }
}
