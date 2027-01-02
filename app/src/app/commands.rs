//! Buttons and shortcuts, and what each of them does.

use egui::{Context, Event, Key, Modifiers};
use ketcher_core::create::Draft;
use ketcher_core::editor::{SelectMode, Tool};
use ketcher_core::elements::element;
use ketcher_core::geom::{Vec2, v2};
use ketcher_core::ket;
use ketcher_core::model::{Atom, BondKind, BondStereo, Brackets, ShapeMode, Struct};
use ketcher_core::polymer;
use ketcher_core::scene::Item;
use ketcher_core::shape::Chain;
use ketcher_core::topology::Topology;
use ketcher_indigo::{Action, Format, Input};

use super::Ketcher;
use crate::create::CreateForm;
use crate::dialogs::{Dialog, TemplateForm};
use crate::error::Error;
use crate::files;
use crate::names::{self, Names};
use crate::worker::{Output, Purpose};

/// Ketcher's own manual, for the version this is a port of.
const HELP: &str =
    "https://github.com/epam/ketcher/blob/master/documentation/help.md#ketcher-overview";

/// A button of a toolbar: its command, name and shortcut.
pub(super) type Button = (&'static str, &'static str, &'static str);

pub(super) const TOP: &[&[Button]] = &[
    &[
        ("clear", "Clear Canvas", "Ctrl+Del"),
        ("open", "Open...", "Ctrl+O"),
        ("save", "Save As...", "Ctrl+S"),
        ("name", "Structure from Name...", "Ctrl+Shift+N"),
    ],
    &[("copy", "Copy", "Ctrl+C"), ("paste", "Paste", "Ctrl+V"), ("cut", "Cut", "Ctrl+X")],
    &[("undo", "Undo", "Ctrl+Z"), ("redo", "Redo", "Ctrl+Shift+Z")],
    &[
        ("arom", "Aromatize", "Alt+A"),
        ("dearom", "Dearomatize", "Ctrl+Alt+A"),
        ("layout", "Layout", "Ctrl+L"),
        ("clean", "Clean Up", "Ctrl+Shift+L"),
        ("cip", "Calculate CIP", "Ctrl+P"),
        ("check", "Check Structure", "Alt+S"),
        ("analyse", "Calculated Values", "Alt+C"),
        ("explicit-hydrogens", "Add/Remove explicit hydrogens", ""),
        ("expand-monomers", "Expand monomers to atoms", ""),
        ("optimize-3d", "3D Optimization", ""),
        ("haworth", "Haworth Projection", ""),
        ("fischer", "Fischer Projection", ""),
        ("open-chain", "Open Chain", ""),
        ("3d", "3D Viewer", ""),
    ],
    // The last group is on the right.
    &[
        ("settings", "Settings", ""),
        ("help", "Help", "?"),
        ("about", "About", ""),
        ("fullscreen-enter", "Fullscreen mode", ""),
    ],
];

/// What the menu of the Copy button has.
pub(super) const COPIES: [Button; 4] = [
    ("copy", "Copy", "Ctrl+C"),
    ("copy-mol", "Copy as MOL", "Ctrl+Shift+M"),
    ("copy-ket", "Copy as KET", "Ctrl+Shift+K"),
    ("copy-image", "Copy Image", "Ctrl+Shift+F"),
];

/// Buttons with several tools behind them show the one used last.
pub(super) const LEFT: &[&[&[Button]]] = &[
    &[
        &[("hand", "Hand tool", "Ctrl+Alt+H"), ("turn-3d", "Turn in 3D", "")],
        &[
            ("select-rectangle", "Rectangle Selection", "Esc"),
            ("select-lasso", "Lasso Selection", "Esc"),
            ("select-structure", "Structure Selection", "Esc"),
        ],
        &[("erase", "Erase", "Del")],
    ],
    &[
        &[
            ("bond-single", "Single Bond", "1"),
            ("bond-double", "Double Bond", "2"),
            ("bond-triple", "Triple Bond", "3"),
            ("bond-up", "Single Up Bond", "1"),
            ("bond-down", "Single Down Bond", "1"),
            ("bond-updown", "Single Up/Down Bond", "1"),
            ("bond-crossed", "Double Cis/Trans Bond", "2"),
            ("bond-aromatic", "Aromatic Bond", "4"),
            ("bond-any", "Any Bond", "0"),
            ("bond-hydrogen", "Hydrogen Bond", ""),
            ("bond-dative", "Dative Bond", ""),
            ("bond-haptic", "Haptic Bond", ""),
            ("bond-singledouble", "Single/Double Bond", ""),
            ("bond-singlearomatic", "Single/Aromatic Bond", ""),
            ("bond-doublearomatic", "Double/Aromatic Bond", ""),
        ],
        &[("chain", "Chain", "")],
        &[("enhanced-stereo", "Stereochemistry", "Alt+E")],
        &[("charge-plus", "Charge Plus", "+")],
        &[("charge-minus", "Charge Minus", "-")],
    ],
    &[
        &[
            ("sgroup", "S-Group [ ]: click two bonds or select atoms", "Ctrl+G"),
            ("sgroup-round", "S-Group ( ): click two bonds or select atoms", ""),
            ("sgroup-curly", "S-Group { }: click two bonds or select atoms", ""),
        ],
        &[
            ("rgroup-label", "R-Group Label Tool", "Ctrl+R"),
            ("rgroup-fragment", "R-Group Fragment Tool", "Ctrl+Shift+R"),
            ("rgroup-attpoints", "Attachment Point Tool", "Ctrl+R"),
        ],
        &[("create-monomer", "Create Monomer", "")],
    ],
    &[
        &[("reaction-plus", "Reaction Plus Tool", "")],
        &[
            ("reaction-arrow-open-angle", "Arrow Open Angle Tool", ""),
            ("reaction-arrow-filled-triangle", "Arrow Filled Triangle Tool", ""),
            ("reaction-arrow-filled-bow", "Arrow Filled Bow Tool", ""),
            ("reaction-arrow-dashed-open-angle", "Arrow Dashed Open Angle Tool", ""),
            ("reaction-arrow-failed", "Failed Arrow Tool", ""),
            ("reaction-arrow-retrosynthetic", "Retrosynthetic Arrow Tool", ""),
            (
                "reaction-arrow-both-ends-filled-triangle",
                "Arrow Both Ends Filled Triangle Tool",
                "",
            ),
            (
                "reaction-arrow-equilibrium-filled-half-bow",
                "Arrow Equilibrium Filled Half Bow Tool",
                "",
            ),
            (
                "reaction-arrow-equilibrium-filled-triangle",
                "Arrow Equilibrium Filled Triangle Tool",
                "",
            ),
            ("reaction-arrow-equilibrium-open-angle", "Arrow Equilibrium Open Angle Tool", ""),
            (
                "reaction-arrow-unbalanced-equilibrium-filled-half-bow",
                "Arrow Unbalanced Equilibrium Filled Half Bow Tool",
                "",
            ),
            (
                "reaction-arrow-unbalanced-equilibrium-open-half-angle",
                "Arrow Unbalanced Equilibrium Open Half Angle Tool",
                "",
            ),
            (
                "reaction-arrow-unbalanced-equilibrium-large-filled-half-bow",
                "Arrow Unbalanced Equilibrium Large Filled Half Bow Tool",
                "",
            ),
            (
                "reaction-arrow-unbalanced-equilibrium-filled-half-triangle",
                "Arrow Unbalanced Equilibrium Filled Half Triangle Tool",
                "",
            ),
            (
                "reaction-arrow-elliptical-arc-arrow-filled-bow",
                "Arrow Elliptical Arc Filled Bow Tool",
                "",
            ),
            (
                "reaction-arrow-elliptical-arc-arrow-filled-triangle",
                "Arrow Elliptical Arc Filled Triangle Tool",
                "",
            ),
            (
                "reaction-arrow-elliptical-arc-arrow-open-angle",
                "Arrow Elliptical Arc Open Angle Tool",
                "",
            ),
            (
                "reaction-arrow-elliptical-arc-arrow-open-half-angle",
                "Arrow Elliptical Arc Open Half Angle Tool",
                "",
            ),
            ("reaction-arrow-multitail", "Multi-Tailed Arrow Tool", ""),
        ],
        &[
            ("reaction-map", "Reaction Mapping Tool", ""),
            ("reaction-unmap", "Reaction Unmapping Tool", ""),
            ("reaction-automap", "Reaction Auto-Mapping Tool", ""),
        ],
    ],
    &[
        &[
            ("shape-ellipse", "Shape Ellipse", ""),
            ("shape-rectangle", "Shape Rectangle", ""),
            ("shape-line", "Shape Line", ""),
        ],
        &[("text", "Add Text", "Alt+T")],
        &[("add-image", "Add Image", "")],
    ],
];

/// The same for macromolecules mode.
pub(super) const LEFT_MACRO: &[&[&[Button]]] =
    &[LEFT[0], &[&[("bond-single", "Single Bond", "1"), ("bond-hydrogen", "Hydrogen Bond", "")]]];

/// Group of the top bar that is only for small molecules.
pub(super) const CHEMISTRY: usize = 3;

pub(super) const ATOMS: [&str; 10] = ["H", "C", "N", "O", "S", "P", "F", "Cl", "Br", "I"];

pub(super) const RINGS: [Button; 9] = [
    ("template-0", "Benzene", "T"),
    ("template-1", "Cyclopentadiene", "T"),
    ("template-2", "Cyclohexane", "T"),
    ("template-3", "Cyclopentane", "T"),
    ("template-4", "Cyclopropane", "T"),
    ("template-5", "Cyclobutane", "T"),
    ("template-6", "Cycloheptane", "T"),
    ("template-7", "Cyclooctane", "T"),
    ("template-lib", "Custom Templates", "Shift+T"),
];

/// Shortcuts with a modifier, and keys that are not characters. The more
/// specific ones come first.
const KEYS: &[(Modifiers, Key, &[&str])] = &[
    (CTRL_SHIFT, Key::Z, &["redo"]),
    (CTRL_SHIFT, Key::L, &["clean"]),
    (CTRL_SHIFT, Key::A, &["deselect"]),
    (CTRL_SHIFT, Key::F, &["copy-image"]),
    (CTRL_SHIFT, Key::M, &["copy-mol"]),
    (CTRL_SHIFT, Key::K, &["copy-ket"]),
    (CTRL_SHIFT, Key::R, &["rgroup-fragment"]),
    (CTRL_ALT, Key::A, &["dearom"]),
    (CTRL_ALT, Key::H, &["hand"]),
    (Modifiers::COMMAND, Key::Delete, &["clear"]),
    (Modifiers::COMMAND, Key::Backspace, &["clear"]),
    (Modifiers::COMMAND, Key::O, &["open"]),
    (Modifiers::COMMAND, Key::S, &["save"]),
    (Modifiers::COMMAND, Key::Z, &["undo"]),
    (Modifiers::COMMAND, Key::Y, &["redo"]),
    (Modifiers::COMMAND, Key::A, &["select-all"]),
    (Modifiers::COMMAND, Key::L, &["layout"]),
    (Modifiers::COMMAND, Key::P, &["cip"]),
    (Modifiers::COMMAND, Key::G, &["sgroup"]),
    (Modifiers::COMMAND, Key::R, &["rgroup-label", "rgroup-attpoints"]),
    (Modifiers::COMMAND, Key::Num0, &["zoom-reset"]),
    (Modifiers::COMMAND, Key::Minus, &["zoom-out"]),
    (Modifiers::COMMAND, Key::Equals, &["zoom-in"]),
    (Modifiers::COMMAND, Key::Plus, &["zoom-in"]),
    (Modifiers::ALT, Key::A, &["arom"]),
    (Modifiers::ALT, Key::S, &["check"]),
    (Modifiers::ALT, Key::C, &["analyse"]),
    (Modifiers::ALT, Key::E, &["enhanced-stereo"]),
    (Modifiers::ALT, Key::H, &["transform-flip-h"]),
    (Modifiers::ALT, Key::V, &["transform-flip-v"]),
    (Modifiers::ALT, Key::T, &["text"]),
    (Modifiers::SHIFT, Key::Tab, SELECTS),
    (Modifiers::SHIFT, Key::Enter, &["repeat-label"]),
    (Modifiers::NONE, Key::Enter, &["type-label"]),
    (Modifiers::NONE, Key::Delete, &["erase"]),
    (Modifiers::NONE, Key::Backspace, &["erase"]),
];

const CTRL_SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };

const CTRL_ALT: Modifiers = Modifiers { alt: true, ..Modifiers::COMMAND };

const SELECTS: &[&str] = &["select-rectangle", "select-lasso", "select-structure"];

const RING_CYCLE: &[&str] = &[
    "template-0",
    "template-1",
    "template-2",
    "template-3",
    "template-4",
    "template-5",
    "template-6",
    "template-7",
];

/// Shortcuts that are characters, whatever key the keyboard has them on.
/// Several commands take turns.
const CHARACTERS: &[(&str, &[&str])] = &[
    ("1", &["bond-single", "bond-up", "bond-down", "bond-updown"]),
    ("2", &["bond-double", "bond-crossed"]),
    ("3", &["bond-triple"]),
    ("4", &["bond-aromatic"]),
    ("0", &["bond-any"]),
    ("+", &["charge-plus"]),
    ("=", &["charge-plus"]),
    ("-", &["charge-minus"]),
    ("t", RING_CYCLE),
    ("5", &["template-3"]),
    ("6", &["template-2"]),
    ("7", &["template-6"]),
    ("8", &["template-7"]),
    ("g", &["grow-dimethyl"]),
    ("T", &["template-lib"]),
    ("h", &["atom-H"]),
    ("c", &["atom-C"]),
    ("n", &["atom-N"]),
    ("o", &["atom-O"]),
    ("s", &["atom-S"]),
    ("p", &["atom-P"]),
    ("f", &["atom-F"]),
    ("l", &["atom-Cl"]),
    ("b", &["atom-Br"]),
    ("i", &["atom-I"]),
    ("a", &["atom-A"]),
    ("q", &["atom-Q"]),
    ("r", &["atom-R"]),
    ("k", &["atom-K"]),
    ("m", &["atom-M"]),
    ("x", &["atom-X"]),
    ("d", &["atom-D"]),
    ("S", &["atom-Si"]),
    ("N", &["atom-Na"]),
    ("B", &["atom-B"]),
    ("*", &["atom-*"]),
    ("?", &["help"]),
];

/// Whether a shortcut's command makes sense for monomers.
fn in_macro_mode(id: &str) -> bool {
    let known = LEFT_MACRO.iter().flat_map(|g| g.iter()).flat_map(|b| b.iter());
    let top = TOP.iter().enumerate().filter(|(i, _)| *i != CHEMISTRY).flat_map(|(_, g)| *g);
    let other = ["delete", "select-all", "deselect", "zoom-in", "zoom-out", "zoom-reset"];
    known.chain(top).chain(&COPIES).any(|b| b.0 == id) || other.contains(&id)
}

/// Ids of all buttons with icons.
pub fn buttons() -> Vec<&'static str> {
    let top = TOP.iter().copied().flatten();
    let left = LEFT.iter().copied().flatten().copied().flatten();
    top.chain(left).chain(&RINGS).chain(&COPIES).map(|b| b.0).collect()
}

/// Everything a button or shortcut can do.
pub fn commands() -> Vec<&'static str> {
    let keys = KEYS.iter().map(|k| k.2).chain(CHARACTERS.iter().map(|c| c.1));
    let mut out = buttons();
    out.extend(keys.flatten().copied());
    out.extend(["period-table", "extended-table"]);
    out.sort_unstable();
    out.dedup();
    out
}

impl Ketcher {
    pub fn choose(&mut self, tool: Tool) {
        self.editor.choose(tool);
    }

    pub fn choose_atom(&mut self, atom: Atom) {
        if let Some(e) = element(&atom.label).filter(|e| !ATOMS.contains(&e.label)) {
            self.recent.retain(|r| *r != e.label);
            self.recent.insert(0, e.label);
            self.recent.truncate(4);
        }
        self.active = format!("atom-{}", atom.label);
        self.choose(Tool::Atom(Box::new(atom)));
    }

    fn tool(&self, id: &str) -> Option<Tool> {
        let bond = |kind, stereo| Some(Tool::Bond { kind, stereo });
        match id {
            "bond-single" if self.is_macro => return Some(Tool::Link { hydrogen: false }),
            "bond-hydrogen" if self.is_macro => return Some(Tool::Link { hydrogen: true }),
            _ => {}
        }
        if let Some(label) = id.strip_prefix("atom-") {
            return Some(Tool::Atom(Box::new(Atom::new(label, Vec2::default()))));
        }
        if let Some(n) = id.strip_prefix("template-").and_then(|n| n.parse::<usize>().ok()) {
            return self.rings.get(n).cloned().map(Tool::Template);
        }
        if let Some(mode) = id.strip_prefix("shape-") {
            return ShapeMode::named(mode).map(Tool::Shape);
        }
        Some(match id {
            "hand" => Tool::Hand,
            "turn-3d" => Tool::Turn,
            "select-rectangle" => Tool::Select(SelectMode::Rectangle),
            "select-lasso" => Tool::Select(SelectMode::Lasso),
            "select-structure" => Tool::Select(SelectMode::Structure),
            "erase" => Tool::Erase,
            "bond-single" => return bond(BondKind::Single, BondStereo::None),
            "bond-up" => return bond(BondKind::Single, BondStereo::Up),
            "bond-down" => return bond(BondKind::Single, BondStereo::Down),
            "bond-updown" => return bond(BondKind::Single, BondStereo::Either),
            "bond-double" => return bond(BondKind::Double, BondStereo::None),
            "bond-crossed" => return bond(BondKind::Double, BondStereo::CisTrans),
            "bond-triple" => return bond(BondKind::Triple, BondStereo::None),
            "bond-aromatic" => return bond(BondKind::Aromatic, BondStereo::None),
            "bond-any" => return bond(BondKind::Any, BondStereo::None),
            "bond-hydrogen" => return bond(BondKind::Hydrogen, BondStereo::None),
            "bond-dative" => return bond(BondKind::Dative, BondStereo::None),
            "bond-singledouble" => return bond(BondKind::SingleOrDouble, BondStereo::None),
            "bond-singlearomatic" => return bond(BondKind::SingleOrAromatic, BondStereo::None),
            "bond-doublearomatic" => return bond(BondKind::DoubleOrAromatic, BondStereo::None),
            "bond-haptic" => Tool::Haptic,
            "chain" => Tool::Chain,
            "charge-plus" => Tool::Charge(1),
            "charge-minus" => Tool::Charge(-1),
            "sgroup" => Tool::SGroup(Brackets::Square),
            "sgroup-round" => Tool::SGroup(Brackets::Round),
            "sgroup-curly" => Tool::SGroup(Brackets::Curly),
            "rgroup-label" => Tool::RGroupLabel,
            "rgroup-fragment" => Tool::RGroupFragment,
            "rgroup-attpoints" => Tool::AttachmentPoint,
            "reaction-plus" => Tool::Plus,
            "reaction-arrow-multitail" => Tool::MultitailArrow,
            "reaction-map" => Tool::Map,
            "reaction-unmap" => Tool::Unmap,
            "text" => Tool::Text,
            "add-image" => Tool::Image,
            _ => Tool::Arrow(id.strip_prefix("reaction-arrow-")?.into()),
        })
    }

    /// Do what a button or shortcut stands for.
    pub fn run(&mut self, ctx: &Context, id: &str) {
        if let Some(tool) = self.tool(id) {
            if let Some(label) = id.strip_prefix("atom-") {
                return self.choose_atom(Atom::new(label, Vec2::default()));
            }
            // Erasing or changing a selection leaves the tool in hand.
            let keeps = match tool {
                Tool::Erase | Tool::Charge(_) => !self.editor.selection.is_empty(),
                Tool::SGroup(_) => self.editor.has_selection_for_group(),
                _ => false,
            };
            if !keeps {
                self.active = id.into();
            }
            for (at, button) in LEFT.iter().chain(LEFT_MACRO).flat_map(|g| g.iter()).enumerate() {
                if let Some(b) = button.iter().find(|b| b.0 == id) {
                    self.last_used[at] = b.0;
                }
            }
            return self.choose(tool);
        }
        match id {
            "clear" => {
                self.editor.edit(|s| *s = Struct::default());
                self.path = None;
            }
            "open" => self.dialog = Some(Dialog::Open { text: String::new(), kind: 0 }),
            "save" => self.dialog = Some(Dialog::save()),
            "name" => self.dialog = Some(Dialog::Name(Box::default())),
            "copy" => self.copy(ctx, false),
            "cut" => self.copy(ctx, true),
            "paste" => {
                if !self.paste_own_picture() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
            }
            "copy-image" => self.copy_image(),
            "copy-ket" => ctx.copy_text(ket::write(&self.chosen_part())),
            "copy-mol" => match files::write_mol(&self.chosen_part()) {
                Some(mol) => ctx.copy_text(mol),
                None => self.say("Copy", "This structure cannot be written as a V2000 Molfile."),
            },
            "undo" => self.editor.undo(),
            "redo" => self.editor.redo(),
            "layout" => self.transform(Action::Layout),
            "clean" => {
                if self.pending.is_some() {
                    return;
                }
                let chosen = self.editor.tidy_projections();
                if chosen.is_empty() {
                    return;
                }
                let order = ket::atom_order(&self.editor.doc).into_iter();
                // No atoms are all of them.
                let is_all =
                    self.editor.selection.is_empty() && chosen.len() == self.editor.doc.atoms.len();
                let at = order.enumerate().filter(|(_, a)| !is_all && chosen.contains(a));
                self.transform(Action::Clean(at.map(|(i, _)| i as i32).collect()));
            }
            "arom" => self.transform(Action::Aromatize),
            "dearom" => self.transform(Action::Dearomatize),
            "cip" => self.transform(Action::CalculateCip),
            "explicit-hydrogens" => self.transform(Action::ToggleHydrogens),
            "expand-monomers" => self.expand_monomers(),
            "check" => self.dialog = Some(Dialog::check()),
            "analyse" => {
                let part = self.chosen_part();
                let (doc, sel) = (&self.editor.doc, &self.editor.selection);
                let t = Topology::new(doc, self.editor.options.valence_mode);
                let chosen =
                    if sel.is_empty() { doc.atoms.ids().collect() } else { doc.atoms_of(sel) };
                let chains = polymer::chains(doc, &t, &chosen);
                if !chains.is_empty() {
                    // Indigo does not weigh repeating units.
                    let left_out = polymer::ions_left_out(doc, &t, &chosen);
                    self.dialog = Some(Dialog::chains(chains, left_out));
                    return;
                }
                let (parts, set) = (names::parts(&part), self.settings.engine());
                let parts = parts.into_iter().map(|p| (ket::write(&p), names::Mixture::of(&p)));
                let (kets, mixtures): (Vec<String>, Vec<_>) = parts.unzip();
                let job = self.worker.run(Purpose::Smiles, move |e| {
                    let smiles = |k: &String| e.convert(k, Input::Auto, Format::Smiles, &set).ok();
                    Ok::<_, Error>(Output::Smiles(kets.iter().map(smiles).collect()))
                });
                self.dialog = Some(Dialog::values(Names::Asked(job, mixtures)));
                let (ket, set) = (ket::write(&part), self.settings.engine());
                self.worker.run(Purpose::Values, move |e| {
                    e.calculate(&ket, &set).map(|v| Output::Values(Box::new(v)))
                });
            }
            "grow-dimethyl" => self.editor.grow_dimethyl(),
            "repeat-label" if self.editor.repeat_label() => {}
            // No label has been given yet that could be repeated.
            "type-label" | "repeat-label" => {
                if let Some(item) = self.editor.labelled_item() {
                    self.dialog = Some(Dialog::label(&self.editor.doc, item));
                }
            }
            "transform-flip-h" => self.editor.flip(false),
            "transform-flip-v" => self.editor.flip(true),
            "enhanced-stereo" => match Dialog::stereo(self) {
                Some(d) => self.dialog = Some(d),
                None => self.say("Stereochemistry", "There are no stereocenters to label."),
            },
            "reaction-automap" => {
                if self.editor.doc.arrows.is_empty() && self.editor.doc.multitail_arrows.is_empty()
                {
                    let text = "Auto-Mapping can only be applied to reactions.";
                    return self.say("Reaction Auto-Mapping", text);
                }
                self.dialog = Some(Dialog::Automap { mode: 0 });
            }
            "settings" => {
                self.dialog = Some(Dialog::Settings {
                    form: Box::new(self.settings.clone()),
                    tab: 0,
                    trouble: None,
                });
            }
            "create-monomer" => {
                if let Some(draft) = Draft::new(&self.editor.doc, &self.editor.selection) {
                    self.dialog = Some(Dialog::Create(Box::new(CreateForm::new(draft))));
                }
            }
            "delete" if self.is_sequence() => self.delete_selected_letters(),
            "delete" => self.editor.delete_selection(),
            "fullscreen-enter" => {
                let on = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!on));
            }
            "help" => ctx.open_url(egui::OpenUrl::new_tab(HELP)),
            "optimize-3d" => match self.editor.optimize_3d() {
                // The next thing to do is to look at it from elsewhere.
                Ok(()) => self.run(ctx, "turn-3d"),
                Err(why) => self.say("3D Optimization", why.text()),
            },
            "haworth" => {
                if let Err(why) = self.editor.haworth() {
                    self.say("Haworth Projection", why.text());
                }
            }
            "fischer" => {
                if let Err(why) = self.editor.open_chain(Chain::Fischer) {
                    self.say("Fischer Projection", why.text());
                }
            }
            "open-chain" => {
                if let Err(why) = self.editor.open_chain(Chain::Zigzag) {
                    self.say("Open Chain", why.text());
                }
            }
            "3d" => self.dialog = Some(Dialog::View3d(Box::default())),
            "about" => self.dialog = Some(Dialog::About),
            "period-table" => self.dialog = Some(Dialog::Periodic { kind: 0, chosen: Vec::new() }),
            "extended-table" => self.dialog = Some(Dialog::Extended),
            "template-lib" => {
                self.dialog = Some(Dialog::Templates(Box::new(TemplateForm::on_tab(0))));
            }
            "select-all" => {
                self.editor.cancel();
                if !matches!(self.editor.tool, Tool::Select(_)) {
                    self.run(ctx, "select-rectangle");
                }
                self.editor.selection = self.editor.doc.select_all();
            }
            "deselect" => self.editor.selection.clear(),
            "zoom-in" => self.step_zoom(1),
            "zoom-out" => self.step_zoom(-1),
            "zoom-reset" => self.zoom_to(1.0, self.canvas.center()),
            _ => debug_assert!(false, "no command {id}"),
        }
    }

    /// A shortcut acts on what is under the pointer if it can, and otherwise
    /// takes up the tool; pressed again it goes to the next in turn.
    fn shortcut(&mut self, ctx: &Context, ids: &[&str]) {
        if self.is_macro && !ids.iter().any(|id| in_macro_mode(id)) {
            return;
        }
        let at = ids.iter().position(|i| *i == self.active).map_or(0, |i| (i + 1) % ids.len());
        let selected = !self.editor.selection.is_empty();
        if !selected
            && !self.editor.is_dragging()
            && self.editor.hover.is_some()
            && let Some(tool) = self.tool(self.next_on_hover(ids))
            && self.editor.use_on_hover(&tool)
        {
            return;
        }
        self.run(ctx, ids[at]);
    }

    /// Over a bond, the same key goes through the kinds of bond in turn.
    fn next_on_hover<'a>(&self, ids: &[&'a str]) -> &'a str {
        let Some(Item::Bond(id)) = self.editor.hover else { return ids[0] };
        let Some(b) = self.editor.doc.bonds.get(id) else { return ids[0] };
        let same = |i: &&str| matches!(self.tool(i), Some(Tool::Bond { kind, stereo }) if (kind, stereo) == (b.kind, b.stereo));
        ids.iter().position(same).map_or(ids[0], |i| ids[(i + 1) % ids.len()])
    }

    /// They move what is selected by a pixel, or by ten with Shift. Without a
    /// selection they go from atom to atom.
    fn arrow_keys(&mut self, ctx: &Context) {
        let ways = [
            (Key::ArrowLeft, v2(-1.0, 0.0)),
            (Key::ArrowRight, v2(1.0, 0.0)),
            (Key::ArrowUp, v2(0.0, -1.0)),
            (Key::ArrowDown, v2(0.0, 1.0)),
        ];
        for (key, way) in ways {
            let is_far = ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, key));
            if !is_far && !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key))
                || self.editor.is_dragging()
            {
                continue;
            }
            if self.editor.selection.is_empty() {
                self.editor.step(way);
            } else {
                let pixels = if is_far { 10.0 } else { 1.0 };
                self.editor.nudge(way * (pixels / self.settings.bond_length));
            }
        }
    }

    pub(super) fn keys(&mut self, ctx: &Context) {
        if self.dialog.is_some() || ctx.egui_wants_keyboard_input() {
            return;
        }
        // Letters and arrows write the sequence instead of choosing tools.
        let typing = self.is_sequence() && self.sequence_keys(ctx);
        if typing {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            let busy = self.editor.is_dragging() || !self.editor.selection.is_empty();
            self.editor.cancel();
            self.editor.selection.clear();
            if !busy || !matches!(self.editor.tool, Tool::Select(_)) {
                self.shortcut(ctx, SELECTS);
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::ALT | Modifiers::SHIFT, Key::C)) {
            self.arrange_ring();
        }
        self.arrow_keys(ctx);
        for (modifiers, key, ids) in KEYS {
            if ctx.input_mut(|i| i.consume_key(*modifiers, *key)) {
                self.shortcut(ctx, ids);
            }
        }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            match e {
                Event::Copy => self.copy(ctx, false),
                Event::Cut => self.copy(ctx, true),
                Event::Paste(text) => self.paste(&text),
                // Without text on the clipboard only the key's release is told.
                Event::Key { key: Key::V, pressed: false, modifiers, .. } if modifiers.command => {
                    self.paste_own_picture();
                }
                Event::Text(t) if !self.is_sequence() => {
                    if let Some((_, ids)) = CHARACTERS.iter().find(|c| c.0 == t) {
                        self.shortcut(ctx, ids);
                    }
                }
                _ => {}
            }
        }
    }
}
