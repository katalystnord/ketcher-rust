//! The main window: toolbars, canvas, shortcuts and files.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use egui::{Color32, Context, Event, Key, Modifiers, Pos2, Rect, Sense, Stroke, Ui, vec2};
use ketcher_core::create::Draft;
use ketcher_core::edit::Selection;
use ketcher_core::editor::{Editor, Pointer, Request, SelectMode, Tool};
use ketcher_core::elements::element;
use ketcher_core::geom::{Vec2, v2};
use ketcher_core::ket;
use ketcher_core::library;
use ketcher_core::model::{
    Atom, BondKind, BondStereo, Id, Image, SGroup, SGroupKind, ShapeMode, Struct,
};
use ketcher_core::monomers::Library;
use ketcher_core::scene::{Item, Scene};
use ketcher_indigo::{Action, Format, Input};

use crate::canvas::{self, Highlights, Pictures, View};
use crate::create::CreateForm;
use crate::dialogs::{self, Answer, Dialog, Libraries, SaveForm, TemplateForm};
use crate::files::{self, Read, Save};
use crate::macromolecules::Panel;
use crate::properties::Measuring;
use crate::sequence::Sequencing;
use crate::settings::{self, Settings};
use crate::theme::{self, icon_button};
use crate::worker::{Output, Purpose, Worker};

const ZOOMS: [f32; 21] = [
    0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.7, 2.0, 2.5, 3.0, 3.5,
    4.0, 5.0,
];
const SNAP_LINE: Color32 = Color32::from_rgb(0x36, 0x5c, 0xff);

/// Ketcher's own manual, for the version this is a port of.
const HELP: &str =
    "https://github.com/epam/ketcher/blob/master/documentation/help.md#ketcher-overview";

/// A button of a toolbar: its command, name and shortcut.
type Button = (&'static str, &'static str, &'static str);

const TOP: &[&[Button]] = &[
    &[
        ("clear", "Clear Canvas", "Ctrl+Del"),
        ("open", "Open...", "Ctrl+O"),
        ("save", "Save As...", "Ctrl+S"),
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
const COPIES: [Button; 4] = [
    ("copy", "Copy", "Ctrl+C"),
    ("copy-mol", "Copy as MOL", "Ctrl+Shift+M"),
    ("copy-ket", "Copy as KET", "Ctrl+Shift+K"),
    ("copy-image", "Copy Image", "Ctrl+Shift+F"),
];

/// Buttons with several tools behind them show the one used last.
const LEFT: &[&[&[Button]]] = &[
    &[
        &[("hand", "Hand tool", "Ctrl+Alt+H")],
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
        &[("sgroup", "S-Group", "Ctrl+G")],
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
const LEFT_MACRO: &[&[&[Button]]] =
    &[LEFT[0], &[&[("bond-single", "Single Bond", "1"), ("bond-hydrogen", "Hydrogen Bond", "")]]];
/// Group of the top bar that is only for small molecules.
const CHEMISTRY: usize = 3;

const ATOMS: [&str; 10] = ["H", "C", "N", "O", "S", "P", "F", "Cl", "Br", "I"];
const RINGS: [Button; 9] = [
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

pub struct Ketcher {
    pub editor: Editor,
    pub settings: Settings,
    pub dialog: Option<Dialog>,
    pub worker: Worker,
    pub libraries: Libraries,
    pub pictures: Pictures,
    /// Findings of the check that are not Indigo's.
    pub own_checks: Vec<(String, String)>,
    /// Command of the tool in hand, for the pressed-in button.
    pub active: String,
    pub zoom: f32,
    /// Where the scene's origin is, from the canvas's corner.
    offset: egui::Vec2,
    canvas: Rect,
    /// Tool last used from each button with several.
    last_used: Vec<&'static str>,
    pub is_macro: bool,
    pub library: Library,
    pub panel: Panel,
    pub sequencing: Sequencing,
    pub measuring: Measuring,
    recent: Vec<&'static str>,
    rings: Vec<Rc<ketcher_core::edit::Template>>,
    /// Transformation being calculated, and the document it is for.
    pending: Option<(u64, u64)>,
    preview: u64,
    pointer: Pointer,
    context: Option<Item>,
    pub(crate) center_soon: bool,
    path: Option<PathBuf>,
    saved: Struct,
    pub leaving: bool,
    copied: Option<(String, Struct)>,
    ghost: Option<(Struct, Scene)>,
    clipboard: Option<clipboard_rs::ClipboardContext>,
    own_picture: Option<OwnPicture>,
    /// Text on its way to the clipboard.
    to_copy: Option<String>,
}

/// The picture last copied, and what it shows.
struct OwnPicture {
    image: Vec<u8>,
    vector: bool,
    part: Struct,
}

/// The clipboard's name of PNG or SVG on each system.
fn picture_format(vector: bool) -> &'static str {
    match (std::env::consts::OS, vector) {
        ("windows", false) => "PNG",
        ("macos", false) => "public.png",
        ("macos", true) => "public.svg-image",
        (_, false) => "image/png",
        (_, true) => "image/svg+xml",
    }
}

/// Whether a shortcut's command makes sense for monomers.
fn in_macro_mode(id: &str) -> bool {
    let known = LEFT_MACRO.iter().flat_map(|g| g.iter()).flat_map(|b| b.iter());
    let top = TOP.iter().enumerate().filter(|(i, _)| *i != CHEMISTRY).flat_map(|(_, g)| *g);
    let other = ["delete", "select-all", "deselect", "zoom-in", "zoom-out", "zoom-reset"];
    known.chain(top).chain(&COPIES).any(|b| b.0 == id) || other.contains(&id)
}

impl Ketcher {
    pub fn new(ctx: &Context, storage: Option<&dyn eframe::Storage>) -> Ketcher {
        canvas::install_fonts(ctx);
        egui_extras::install_image_loaders(ctx);
        // Like Ketcher, whose canvas and icons are made for a light background.
        ctx.set_theme(egui::Theme::Light);
        theme::install(ctx);
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut settings: Settings =
            storage.and_then(|s| eframe::get_value(s, "settings")).unwrap_or_default();
        settings.keep_to_limits();
        let worker = Worker::new(ctx);
        let (mut library, mut panel) = (Library::get().clone(), Panel::default());
        if let Some(own) = storage.and_then(|s| s.get_string("monomers")) {
            library.restore(&own);
            worker.set_monomers(library.text());
        }
        if let Some(kept) = storage.and_then(|s| eframe::get_value(s, "favorites")) {
            panel.favorites = kept;
        }
        let mut editor = Editor::new(Struct::default(), settings.options());
        editor.rotation_step = settings.rotation_step;
        Ketcher {
            editor,
            settings,
            dialog: None,
            worker,
            libraries: {
                let mut libraries = Libraries::default();
                if let Some(own) = storage.and_then(|s| s.get_string("templates")) {
                    libraries.restore(own);
                }
                libraries
            },
            pictures: Pictures::default(),
            own_checks: Vec::new(),
            active: "select-rectangle".into(),
            zoom: 1.0,
            offset: vec2(0.0, 0.0),
            canvas: Rect::NOTHING,
            last_used: LEFT
                .iter()
                .chain(LEFT_MACRO)
                .flat_map(|g| g.iter())
                .map(|b| b[0].0)
                .collect(),
            is_macro: false,
            library,
            panel,
            sequencing: Sequencing::default(),
            measuring: Measuring::default(),
            recent: Vec::new(),
            rings: library::read(library::RINGS),
            pending: None,
            preview: 0,
            pointer: Pointer::default(),
            context: None,
            center_soon: true,
            path: None,
            saved: Struct::default(),
            leaving: false,
            copied: None,
            ghost: None,
            clipboard: None,
            own_picture: None,
            to_copy: None,
        }
    }

    pub fn canvas_width(&self) -> f32 {
        self.canvas.width()
    }

    pub fn view(&self) -> View {
        View { scale: self.zoom, origin: self.canvas.min + self.offset }
    }

    /// Where a point of the document is on the screen.
    pub fn to_screen(&self, p: Vec2) -> Pos2 {
        self.view().pos(p * self.settings.bond_length)
    }
    fn to_doc(&self, p: Pos2) -> Vec2 {
        self.view().back(p) * (1.0 / self.settings.bond_length)
    }

    pub(crate) fn say(&mut self, title: &str, text: impl Into<String>) {
        self.dialog = Some(Dialog::message(title, text));
    }

    // ---- tools and commands ----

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
            "chain" => Tool::Chain,
            "charge-plus" => Tool::Charge(1),
            "charge-minus" => Tool::Charge(-1),
            "sgroup" => Tool::SGroup,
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
            let keeps = !self.editor.selection.is_empty()
                && matches!(tool, Tool::Erase | Tool::SGroup | Tool::Charge(_));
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
                let chosen = self.editor.doc.atoms_of(&self.editor.selection);
                let order = ket::atom_order(&self.editor.doc).into_iter();
                let at = order.enumerate().filter(|(_, a)| chosen.contains(a));
                self.transform(Action::Clean(at.map(|(i, _)| i as i32).collect()));
            }
            "arom" => self.transform(Action::Aromatize),
            "dearom" => self.transform(Action::Dearomatize),
            "cip" => self.transform(Action::CalculateCip),
            "explicit-hydrogens" => self.transform(Action::ToggleHydrogens),
            "expand-monomers" => self.expand_monomers(),
            "check" => self.dialog = Some(Dialog::check()),
            "analyse" => {
                self.dialog = Some(Dialog::values());
                let (ket, set) = (ket::write(&self.chosen_part()), self.settings.engine());
                self.worker.run(Purpose::Values, move |e| {
                    e.calculate(&ket, &set).map(|v| Output::Values(Box::new(v)))
                });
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

    fn keys(&mut self, ctx: &Context) {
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

    // ---- clipboard ----

    /// The selection, or everything when nothing is selected.
    pub(crate) fn chosen_part(&self) -> Struct {
        let e = &self.editor;
        if e.selection.is_empty() { e.doc.clone() } else { e.doc.copy(&e.selection) }
    }

    fn copy(&mut self, ctx: &Context, cut: bool) {
        if self.editor.selection.is_empty() {
            return;
        }
        let part = self.chosen_part();
        match self.settings.copy_format {
            0 | 1 => {
                if !self.copy_picture(part, self.settings.copy_format == 1) {
                    return;
                }
            }
            3 if !self.worker.is_missing() => {
                let (ket, set) = (ket::write(&part), self.settings.engine());
                self.worker.run(Purpose::Copy(Box::new(part)), move |e| {
                    e.convert(&ket, Input::Auto, Format::Smiles, &set).map(Output::Text)
                });
            }
            _ => {
                // Other programs know molfiles; KET holds what those cannot.
                let text = files::write_mol(&part).unwrap_or_else(|| ket::write(&part));
                ctx.copy_text(text.clone());
                self.copied = Some((text, part));
            }
        }
        if cut {
            self.editor.delete_selection();
        }
    }

    pub fn paste(&mut self, text: &str) {
        // What was copied here comes back whole.
        let same = |a: &str| a.lines().eq(text.lines());
        match self.copied.clone().filter(|(t, _)| same(t)) {
            Some((_, part)) => self.insert(part),
            None => self.read(text.as_bytes(), Purpose::Insert),
        }
    }

    fn insert(&mut self, part: Struct) {
        if part.is_empty() {
            return self.say("Paste", "There is no structure in this.");
        }
        self.active = "paste".into();
        self.choose(Tool::Paste(Rc::new(part)));
        self.editor.hover(&self.pointer);
    }

    pub fn copy_image(&mut self) {
        let part = self.chosen_part();
        if part.is_empty() {
            return self.say("Copy Image", "There is nothing on the canvas.");
        }
        self.copy_picture(part, false);
    }

    /// Put a picture on the clipboard that knows its size on paper, so that it
    /// arrives in a document as large as it is drawn.
    fn copy_picture(&mut self, part: Struct, vector: bool) -> bool {
        use clipboard_rs::{Clipboard, ClipboardContent, ClipboardContext};
        let dpi = 300.0;
        let options = &self.editor.options;
        let image = if vector {
            Some(ketcher_core::svg::export(&part, options, 10.0).into_bytes())
        } else {
            files::picture(&part, options, dpi)
                .and_then(|(size, pixels)| files::png(size, &pixels, dpi))
        };
        let Some(image) = image else {
            self.say("Copy Image", "The image could not be made.");
            return false;
        };
        if self.clipboard.is_none() {
            self.clipboard = ClipboardContext::new().ok();
        }
        let content = ClipboardContent::Other(picture_format(vector).into(), image.clone());
        match self.clipboard.as_ref().map(|c| c.set(vec![content])) {
            Some(Ok(())) => {
                self.own_picture = Some(OwnPicture { image, vector, part });
                return true;
            }
            Some(Err(e)) => self.say("Copy Image", format!("The clipboard refused it: {e}")),
            None => self.say("Copy Image", "The clipboard cannot be reached."),
        }
        false
    }

    /// A picture copied here is pasted as the structure it shows, as long as it
    /// is still the one on the clipboard.
    fn paste_own_picture(&mut self) -> bool {
        use clipboard_rs::Clipboard;
        let (Some(own), Some(clipboard)) = (&self.own_picture, &self.clipboard) else {
            return false;
        };
        let now = clipboard.get_buffer(picture_format(own.vector));
        if !now.is_ok_and(|b| b == own.image) {
            self.own_picture = None;
            return false;
        }
        self.insert(own.part.clone());
        true
    }

    // ---- files ----

    /// Read text or a file; the structure arrives now or when Indigo is done.
    pub fn read(&mut self, bytes: &[u8], purpose: Purpose) {
        match files::read(bytes) {
            Read::Done(s) => self.arrived(*s, &purpose),
            Read::Failed(e) => self.say("Cannot read this", e),
            Read::Engine { text, input, layout } => {
                let set = self.settings.engine();
                self.worker
                    .run(purpose, move |e| e.open(&text, input, layout, &set).map(Output::Text));
            }
        }
    }

    /// Read text whose format cannot be told from what it looks like.
    pub fn read_as(&mut self, text: String, input: Input, purpose: Purpose) {
        let set = self.settings.engine();
        self.worker.run(purpose, move |e| e.open(&text, input, false, &set).map(Output::Text));
    }

    fn arrived(&mut self, s: Struct, purpose: &Purpose) {
        if *purpose == Purpose::Insert {
            return self.insert(s);
        }
        // Undo brings back what was there before.
        self.editor.edit(|doc| *doc = s.clone());
        self.editor.selection.clear();
        self.saved = s;
        self.center_soon = true;
    }

    pub fn open_path(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(bytes) => {
                self.read(&bytes, Purpose::Open);
                self.path = Some(path.into());
            }
            Err(e) => self.say("Cannot open this file", format!("{}: {e}", path.display())),
        }
    }

    pub fn open_file_dialog(&mut self) {
        let all = [
            "ket", "mol", "rxn", "sdf", "rdf", "smi", "smiles", "cxsmi", "smarts", "inchi", "cml",
            "cdxml", "cdx", "fasta", "fas", "fa", "helm", "idt", "seq", "biln", "txt",
        ];
        let picked = rfd::FileDialog::new()
            .add_filter("Structures", &all)
            .add_filter("All files", &["*"])
            .pick_file();
        if let Some(path) = picked {
            self.open_path(&path);
        }
    }

    /// Returns whether a file was written.
    pub fn save_file_dialog(
        &mut self,
        name: &str,
        ending: &str,
        format: usize,
        text: &str,
    ) -> bool {
        let picked = rfd::FileDialog::new()
            .set_file_name(format!("{name}.{ending}"))
            .add_filter(files::SAVES[format].0, &[ending])
            .save_file();
        let Some(path) = picked else { return false };
        let how = files::SAVES[format].2;
        let bytes = match how {
            Save::Png | Save::Engine(ketcher_indigo::Format::CdxBase64) => files::from_base64(text),
            _ => Some(text.as_bytes().to_vec()),
        };
        let result = bytes.ok_or_else(|| "it could not be encoded".to_string());
        match result.and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string())) {
            Ok(()) => {
                if matches!(how, Save::Ket | Save::Mol | Save::Engine(_)) {
                    self.saved = self.editor.doc.clone();
                    self.path = Some(path);
                }
                true
            }
            Err(e) => {
                self.say("Cannot save this file", format!("{}: {e}", path.display()));
                false
            }
        }
    }

    /// Make the text for the Save window.
    pub fn start_preview(&mut self, form: &mut SaveForm) {
        let doc = &self.editor.doc;
        form.text = Some(match files::SAVES[form.format].2 {
            _ if doc.is_empty() => Err("There is nothing on the canvas.".into()),
            Save::Ket => Ok(ket::write(doc)),
            Save::Svg => Ok(ketcher_core::svg::export(doc, &self.editor.options, 10.0)),
            Save::Png => {
                let dpi = self.settings.image_dpi() as f32;
                files::picture(doc, &self.editor.options, dpi)
                    .and_then(|(size, pixels)| files::png(size, &pixels, dpi))
                    .map(|b| files::to_base64(&b))
                    .ok_or_else(|| "The image could not be made.".into())
            }
            how => {
                let own = if how == Save::Mol { files::write_mol(doc) } else { None };
                if let Some(text) = own {
                    Ok(text)
                } else {
                    let format = match how {
                        Save::Engine(f) => f,
                        _ => ketcher_indigo::Format::MolV2000,
                    };
                    let (ket, set) = (ket::write(doc), self.settings.engine());
                    self.preview = self.worker.run(Purpose::Preview, move |e| {
                        let input = ketcher_indigo::Input::Auto;
                        e.convert(&ket, input, format, &set).map(Output::Text)
                    });
                    form.job = Some(self.preview);
                    form.text = None;
                    return;
                }
            }
        });
    }

    fn place_image(&mut self, at: Vec2) {
        let picked = rfd::FileDialog::new()
            .add_filter("Images", &["png", "svg", "jpg", "jpeg", "bmp"])
            .pick_file();
        let Some(path) = picked else { return };
        match std::fs::read(&path) {
            Ok(bytes) => self.add_image(&bytes, at),
            Err(e) => self.say("Cannot open this file", format!("{}: {e}", path.display())),
        }
    }

    pub fn add_image(&mut self, bytes: &[u8], at: Vec2) {
        let size = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()
            .and_then(|r| Some((r.format()?.to_mime_type().to_string(), r.into_dimensions().ok()?)))
            .or_else(|| {
                let drawn = std::cell::Cell::new((0, 0));
                let small = |w: f32, h: f32| {
                    drawn.set((w.ceil() as u32, h.ceil() as u32));
                    16.0 / w.max(h)
                };
                files::render_svg(bytes, small)?;
                Some(("image/svg+xml".into(), drawn.get()))
            });
        let Some((format, (w, h))) = size else {
            return self.say("Add Image", "This is not an image that can be shown.");
        };
        let scale = 1.0 / self.settings.bond_length;
        let (w, h) = (f64::from(w) * scale, f64::from(h) * scale);
        let rect = ketcher_core::geom::Rect::centered(at, w, h);
        let data = files::to_base64(bytes);
        self.editor.edit(|s| s.images.add(Image { format, rect, data }));
    }

    // ---- Indigo ----

    /// Show every monomer as the atoms it is made of, or as itself again.
    /// Indigo works out where the atoms go, so they do not sit on top of one
    /// another; folding them away again needs no engine.
    fn expand_monomers(&mut self) {
        let doc = &self.editor.doc;
        if doc.monomers.is_empty() {
            let text = "There are no monomers on the canvas.";
            return self.say("Expand monomers to atoms", text);
        }
        let ids: Vec<_> = doc.monomers.ids().collect();
        let can = |s: &ketcher_core::model::Struct, id| s.monomer_atoms(id).is_some();
        let any_folded = ids.iter().any(|id| can(doc, *id) && !doc.is_expanded(*id));
        if !any_folded {
            return self.editor.edit(|s| {
                for id in s.monomers.ids().collect::<Vec<_>>() {
                    s.set_monomer_expanded(id, false);
                }
            });
        }
        if self.pending.is_some() {
            return;
        }
        self.editor.cancel();
        let (ket, set) = (ket::write(&self.editor.doc), self.settings.engine());
        let purpose = Purpose::Replace { rescale: false };
        let action = Action::ExpandMonomers;
        let job =
            self.worker.run(purpose, move |e| e.transform(&ket, &action, &set).map(Output::Text));
        self.pending = Some((job, self.editor.revision));
    }

    pub fn transform(&mut self, action: Action) {
        if self.editor.doc.atoms.is_empty() || self.pending.is_some() {
            return;
        }
        self.editor.cancel();
        let (ket, set) = (ket::write(&self.editor.doc), self.settings.engine());
        let purpose = Purpose::Replace { rescale: action == Action::Layout };
        let job =
            self.worker.run(purpose, move |e| e.transform(&ket, &action, &set).map(Output::Text));
        self.pending = Some((job, self.editor.revision));
    }

    fn finished(&mut self, id: u64, purpose: Purpose, result: Result<Output, String>) {
        match (purpose, result) {
            (Purpose::Preview, r) => {
                if let Some(Dialog::Save(form)) = &mut self.dialog
                    && form.job == Some(id)
                {
                    form.job = None;
                    form.text = Some(r.map(|o| match o {
                        Output::Text(t) => t,
                        Output::Values(_) => String::new(),
                    }));
                }
            }
            (Purpose::Copy(part), Ok(Output::Text(text))) => {
                self.to_copy = Some(text.clone());
                self.copied = Some((text, *part));
            }
            (Purpose::Check, Ok(Output::Text(json))) => {
                if let Some(Dialog::Check { results, .. }) = &mut self.dialog {
                    *results = Some(dialogs::check_results(&self.own_checks, &json));
                }
            }
            (Purpose::MacroValues, result) => match result {
                Ok(Output::Text(json)) => self.measured(&json),
                _ => self.measuring.chains.clear(),
            },
            (Purpose::Values, Ok(Output::Values(v))) => {
                if let Some(Dialog::Values { values, .. }) = &mut self.dialog {
                    *values = Some(v);
                }
            }
            (Purpose::Replace { rescale }, result) => {
                let current = self.pending.take().is_some_and(|p| p == (id, self.editor.revision));
                match result {
                    // The drawing went on while Indigo was busy: keep that.
                    _ if !current => {}
                    Ok(Output::Text(text)) => match ket::read(&text) {
                        Ok(mut s) => {
                            if rescale {
                                s.rescale();
                            }
                            self.editor.edit(|doc| *doc = s);
                            self.editor.selection.clear();
                            self.center_soon = rescale;
                        }
                        Err(e) => self.say("Indigo", e.to_string()),
                    },
                    Ok(_) => {}
                    Err(e) => self.say("Indigo", e),
                }
            }
            (purpose, Ok(Output::Text(text))) => match ket::read(&text) {
                Ok(s) => self.arrived(s, &purpose),
                Err(e) => self.say("Cannot read this", e.to_string()),
            },
            (_, Err(e)) => self.say("Indigo", e),
            _ => {}
        }
    }

    pub fn apply_settings(&mut self, s: Settings) {
        self.editor.options = s.options();
        self.editor.options.snake = self.is_snake();
        self.editor.options.sequence = self.is_sequence();
        self.editor.rotation_step = s.rotation_step;
        self.settings = s;
        self.editor.refresh();
    }

    // ---- the view ----

    fn zoom_to(&mut self, zoom: f32, around: Pos2) {
        let zoom = zoom.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
        let from = around - self.canvas.min;
        self.offset = from - (from - self.offset) * (zoom / self.zoom);
        self.zoom = zoom;
    }

    fn step_zoom(&mut self, by: i32) {
        let next = if by > 0 {
            ZOOMS.iter().find(|z| **z > self.zoom + 0.01)
        } else {
            ZOOMS.iter().rev().find(|z| **z < self.zoom - 0.01)
        };
        if let Some(z) = next {
            self.zoom_to(*z, self.canvas.center());
        }
    }

    /// Bring everything into view.
    fn center(&mut self) {
        let Some(b) = self.editor.scene.bounds() else {
            self.offset = self.canvas.size() / 2.0;
            return;
        };
        let into = Rect::from_min_size(Pos2::ZERO, self.canvas.size()).shrink(30.0);
        let v = View::fit(b, into, self.zoom.max(1.0));
        (self.zoom, self.offset) = (v.scale.max(ZOOMS[0]), v.origin.to_vec2());
    }

    fn canvas_ui(&mut self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Canvas"));
        if rect.size() != self.canvas.size() && self.canvas.is_positive() {
            // Keep the middle in the middle.
            self.offset += (rect.size() - self.canvas.size()) / 2.0;
        }
        self.canvas = rect;
        if self.center_soon && !self.editor.is_dragging() {
            self.center();
            self.center_soon = false;
        }
        if self.dialog.is_none() {
            self.pointer_input(ui, &response);
        }
        response.context_menu(|ui| self.context_menu(ui));
        self.paint(ui, rect);
        self.selection_tools(ui.ctx(), rect);
    }

    /// Small buttons above what is selected.
    fn selection_tools(&mut self, ctx: &Context, canvas: Rect) {
        if self.dialog.is_some() || self.leaving || self.editor.is_dragging() {
            return;
        }
        let Some((_, grip)) = self.editor.rotation_handle() else { return };
        let at = self.to_screen(grip) - vec2(50.0, 54.0);
        let room = Rect::from_min_max(canvas.min, canvas.max - vec2(100.0, 28.0));
        let area = egui::Area::new("selection-tools".into()).order(egui::Order::Middle);
        area.fixed_pos(room.clamp(at)).constrain(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (id, name) in [
                    ("transform-flip-h", "Flip horizontally"),
                    ("transform-flip-v", "Flip vertically"),
                    ("delete", "Delete selection"),
                ] {
                    let frame = theme::group(egui::Margin::ZERO);
                    if frame.show(ui, |ui| icon_button(ui, id, name, false)).inner.clicked() {
                        self.run(ctx, id);
                    }
                }
            });
        });
    }

    fn pointer_input(&mut self, ui: &Ui, response: &egui::Response) {
        let (modifiers, scroll, zoom) =
            ui.input(|i| (i.modifiers, i.smooth_scroll_delta(), i.zoom_delta()));
        let Some(at) = ui.input(|i| i.pointer.latest_pos()) else {
            self.editor.leave();
            return;
        };
        let over = response.contains_pointer();
        if over && zoom != 1.0 {
            self.zoom_to(self.zoom * zoom, at);
        } else if over {
            self.offset += scroll;
        }
        let p = Pointer {
            at: self.to_doc(at),
            shift: modifiers.shift,
            ctrl: modifiers.command,
            alt: modifiers.alt,
        };
        self.pointer = p;
        let (pressed, down, released, middle, moved) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.primary_pressed(),
                p.primary_down(),
                p.primary_released(),
                p.middle_down(),
                p.delta(),
            )
        });
        let hand = matches!(self.editor.tool, Tool::Hand);
        if hand && down && response.is_pointer_button_down_on() || middle && over {
            self.offset += moved;
            return;
        }
        if hand {
            return;
        }
        if response.secondary_clicked() {
            self.context = self.editor.pick(p.at, &|i| i != Item::Decoration);
        }
        if pressed && over {
            self.editor.press(&p);
            if self.is_sequence() {
                self.caret_to(at);
            }
        }
        // A quick click can come and go within one frame.
        if released {
            let pasted = matches!(self.editor.tool, Tool::Paste(_)) && over;
            self.editor.release(&p);
            if response.double_clicked() {
                self.editor.double_click(&p);
            }
            if pasted && self.settings.reset_to_select < 2
                || over && self.settings.reset_to_select == 0
            {
                let kept = std::mem::take(&mut self.editor.selection);
                self.run(ui.ctx(), "select-rectangle");
                self.editor.selection = kept;
            }
        } else if pressed {
            // Dragging starts with the next frame.
        } else if down {
            self.editor.drag(&p, 1.0 / (f64::from(self.zoom) * self.settings.bond_length));
        } else if over {
            self.editor.hover(&p);
        } else {
            self.editor.leave();
        }
        ui.ctx().set_cursor_icon(match self.editor.tool {
            _ if !over => egui::CursorIcon::Default,
            Tool::Select(_) if self.editor.hover.is_some() => egui::CursorIcon::PointingHand,
            Tool::Select(_) => egui::CursorIcon::Default,
            Tool::Text => egui::CursorIcon::Text,
            _ => egui::CursorIcon::Crosshair,
        });
    }

    fn paint(&mut self, ui: &Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::CANVAS);
        let view = self.view();
        let e = &self.editor;
        let lights = Highlights { doc: &e.doc, scene: &e.scene, options: &e.options };
        if self.is_sequence() {
            self.paint_sequence(ui, &painter);
            let e = &self.editor;
            canvas::paint(&painter, &view, &e.scene, &e.doc, &mut self.pictures, 1.0);
            return;
        }
        lights.paint(&painter, &view, &e.selection, canvas::SELECTED, Stroke::NONE);
        if let Some(item) = e.hover {
            let on = e.selection.contains(&item);
            let fill = if on { canvas::HOVERED } else { Color32::TRANSPARENT };
            let line = Stroke::new(1.2, canvas::HOVER_LINE);
            lights.paint(&painter, &view, &Selection::from([item]), fill, line);
        }
        canvas::paint(&painter, &view, &e.scene, &e.doc, &mut self.pictures, 1.0);
        // What would be joined on letting go.
        let targets = e.merge.atoms.values().map(|to| Item::Atom(*to));
        let targets = targets.chain(e.merge.bonds.values().map(|to| Item::Bond(*to)));
        let line = Stroke::new(1.5, SNAP_LINE);
        lights.paint(&painter, &view, &targets.collect(), Color32::TRANSPARENT, line);

        let scale = self.settings.bond_length;
        let pos = |p: Vec2| view.pos(p * scale);
        let accent = Stroke::new(1.2, canvas::HOVER_LINE);
        let single = (e.selection.len() == 1).then(|| e.selection.first().copied()).flatten();
        for item in [single, e.hover].into_iter().flatten() {
            for (_, at) in e.handles(item) {
                painter.circle(pos(at), 4.0, Color32::WHITE, accent);
            }
        }
        if let Some((center, grip)) = e.rotation_handle()
            && let Some(bounds) = e.selection_box()
        {
            let (c, g) = (pos(center), pos(grip));
            let line = Stroke::new(1.0, theme::FRAME);
            let frame = Rect::from_min_max(pos(bounds.min), pos(bounds.max));
            let frame = frame.expand(0.575 * scale as f32 * self.zoom);
            let mut outline = Vec::new();
            egui::epaint::tessellator::path::rounded_rectangle(&mut outline, frame, 20.0.into());
            outline.push(outline[0]);
            painter.extend(egui::Shape::dashed_line(&outline, line, 3.0, 1.5));
            let link = [g, Pos2::new(g.x, frame.top())];
            painter.extend(egui::Shape::dashed_line(&link, line, 3.0, 1.5));
            painter.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], line);
            painter.line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)], line);
            let over = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| p.distance(g) < 11.0);
            let fill = if over { SNAP_LINE } else { theme::FRAME };
            painter.circle_filled(g, 10.0, fill);
            // Two arrows that go around.
            let white = Stroke::new(1.4, Color32::WHITE);
            for turn in [0.0, std::f32::consts::PI] {
                let at = |a: f32, r: f32| g + egui::Vec2::angled(turn + a) * r;
                let arc = (0..=8).map(|i| at(0.3 + i as f32 * 0.25, 5.2)).collect();
                painter.line(arc, white);
                let head = vec![at(2.95, 5.4), at(2.2, 7.6), at(2.2, 2.8)];
                painter.add(egui::Shape::convex_polygon(head, Color32::WHITE, Stroke::NONE));
            }
        }
        if e.marquee.len() > 1 {
            let points: Vec<Pos2> = e.marquee.iter().map(|p| pos(*p)).collect();
            let mut outline = points;
            outline.push(outline[0]);
            painter.extend(egui::Shape::dashed_line(
                &outline,
                Stroke::new(1.0, Color32::GRAY),
                4.0,
                3.0,
            ));
        }
        if let Some([a, b]) = e.link {
            painter.line_segment([pos(a), pos(b)], line);
        }
        if let Some(ghost) = &e.ghost {
            if self.ghost.as_ref().is_none_or(|(s, _)| s != ghost) {
                self.ghost = Some((ghost.clone(), Scene::new(ghost, &e.options)));
            }
        } else {
            self.ghost = None;
        }
        if let Some((s, scene)) = &self.ghost {
            canvas::paint(&painter, &view, scene, s, &mut self.pictures, 0.6);
        }
        if !e.info.is_empty() {
            let at = pos(self.pointer.at) + vec2(14.0, -14.0);
            let font = egui::FontId::proportional(13.0);
            let galley = painter.layout_no_wrap(e.info.clone(), font, Color32::BLACK);
            let back = Rect::from_min_size(at, galley.size()).expand(4.0);
            painter.rect_filled(back, 3.0, Color32::from_white_alpha(230));
            painter.galley(at, galley, Color32::BLACK);
        }
        if e.doc.is_empty() && e.ghost.is_none() && self.dialog.is_none() {
            let text = "Choose a tool on the left, or open or paste a structure";
            let font = egui::FontId::proportional(15.0);
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, font, Color32::GRAY);
        }
    }

    fn context_menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut ask: Option<Request> = None;
        // On something selected the menu is for the whole selection.
        let item = self.context;
        let part_of_selection = item.is_some_and(|i| self.editor.selection.contains(&i));
        let chosen: Selection = if part_of_selection {
            self.editor.selection.clone()
        } else {
            item.into_iter().collect()
        };
        let atoms: Vec<Id> = chosen
            .iter()
            .filter_map(|i| if let Item::Atom(a) = i { Some(*a) } else { None })
            .collect();
        let bonds: Vec<Id> = chosen
            .iter()
            .filter_map(|i| if let Item::Bond(b) = i { Some(*b) } else { None })
            .collect();
        if !atoms.is_empty() && ui.button("Edit Atom...").clicked() {
            ask = Some(Request::Atoms(atoms.clone()));
        }
        if !bonds.is_empty() {
            if ui.button("Edit Bond...").clicked() {
                ask = Some(Request::Bonds(bonds.clone()));
            }
            ui.menu_button("Bond Type", |ui| {
                for (name, kind, stereo) in dialogs::BONDS {
                    if ui.button(name).clicked() {
                        let before = std::mem::replace(
                            &mut self.editor.selection,
                            bonds.iter().map(|b| Item::Bond(*b)).collect(),
                        );
                        self.editor.choose(Tool::Bond { kind, stereo });
                        self.editor.selection = before;
                    }
                }
            });
        }
        if let [a] = atoms[..] {
            if ui.button("Attachment Points...").clicked() {
                ask = Some(Request::AttachmentPoints(a));
            }
            if ui.button("R-Group Fragment...").clicked() {
                ask = Some(Request::RGroupFragment(a));
            }
        }
        let some = self.editor.doc.atoms_of(&chosen);
        if !some.is_empty() && !matches!(item, Some(Item::SGroup(_) | Item::SGroupData(_))) {
            if ui.button("Create S-Group...").clicked() {
                ask = Some(Request::SGroup { id: None, atoms: some });
            }
            let stereo = self.editor.doc.atoms.iter();
            let stereo = stereo.filter(|(id, a)| atoms.contains(id) && a.stereo_label.is_some());
            if stereo.count() > 0 && ui.button("Enhanced Stereochemistry...").clicked() {
                self.editor.selection = chosen.clone();
                self.run(&ctx, "enhanced-stereo");
            }
        }
        if let Some(Item::SGroup(g) | Item::SGroupData(g)) = item {
            self.group_menu(ui, g, &mut ask);
        }
        match item {
            Some(Item::RGroup(n)) if ui.button("R-Group Logic...").clicked() => {
                ask = Some(Request::RGroupLogic(n));
            }
            Some(Item::Text(t)) if ui.button("Edit Text...").clicked() => {
                ask = Some(Request::Text { id: Some(t), at: self.pointer.at });
            }
            Some(Item::Multitail(m)) if ui.button("Add New Tail").clicked() => {
                let added = self
                    .editor
                    .edit(|s| s.multitail_arrows.get_mut(m).is_some_and(|m| m.add_tail()));
                if !added {
                    self.say("Multi-Tailed Arrow", "There is no room for another tail.");
                }
            }
            _ => {}
        }
        if self.is_macro && self.can_antisense() {
            if ui.button("Create Antisense RNA Strand").clicked() {
                self.create_antisense(false);
            }
            if ui.button("Create Antisense DNA Strand").clicked() {
                self.create_antisense(true);
            }
        }
        if !chosen.is_empty() {
            if ui.button("Delete").clicked() {
                self.editor.edit(|s| s.delete(&chosen));
            }
        } else {
            for (id, name) in
                [("paste", "Paste"), ("select-all", "Select All"), ("copy-image", "Copy Image")]
            {
                if ui.button(name).clicked() {
                    self.run(&ctx, id);
                }
            }
            if ui.button("Show Everything").clicked() {
                self.center_soon = true;
            }
        }
        if let Some(request) = ask {
            self.dialog = Dialog::from_request(self, request);
        }
    }

    fn group_menu(&mut self, ui: &mut Ui, id: Id, ask: &mut Option<Request>) {
        let Some(g) = self.editor.doc.sgroups.get(id) else { return };
        let (contracted, sup) = (SGroup::is_contracted(g), g.kind == SGroupKind::Superatom);
        let atoms = g.atoms.iter().copied().collect();
        if sup {
            let name = if contracted { "Expand Abbreviation" } else { "Contract Abbreviation" };
            if ui.button(name).clicked() {
                self.editor.edit(|s| s.set_expanded(id, contracted));
            }
        } else if ui.button("Edit S-Group...").clicked() {
            *ask = Some(Request::SGroup { id: Some(id), atoms });
        }
        let name = if sup { "Remove Abbreviation" } else { "Remove S-Group" };
        if ui.button(name).clicked() {
            self.editor.edit(|s| s.sgroups.remove(id));
        }
    }

    // ---- toolbars ----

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

    fn top_bar(&mut self, ui: &mut Ui) {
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

    fn left_bar(&mut self, ui: &mut Ui) {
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

    fn right_bar(&mut self, ui: &mut Ui) {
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

    fn bottom_bar(&mut self, ui: &mut Ui) {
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

    fn has_changes(&self) -> bool {
        self.editor.doc != self.saved
    }

    fn closing(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.has_changes() && !self.leaving {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leaving = true;
        }
        if !self.leaving {
            return;
        }
        let buttons = &["Save As...", "Cancel", "<Close without Saving"];
        let answer = dialogs::window(ctx, "Close without saving?", 380.0, buttons, true, |ui| {
            ui.label("The drawing has changes that are not in a file.");
            Answer::Stay
        });
        match answer {
            Answer::Stay => return,
            Answer::Apply => self.dialog = Some(Dialog::save()),
            Answer::Cancel => {}
            Answer::Other => {
                self.saved = self.editor.doc.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        self.leaving = false;
    }

    /// One frame of the whole window.
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        while let Some((id, purpose, result)) = self.worker.poll() {
            self.finished(id, purpose, result);
        }
        if let Some(text) = self.to_copy.take() {
            ctx.copy_text(text);
        }
        self.keys(&ctx);
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(path) = dropped.first().and_then(|f| f.path.clone()) {
            self.open_path(&path);
        }

        // The tools lie on the canvas, without lines around them.
        let bar = |left, right, top, bottom| {
            let margin = egui::Margin { left, right, top, bottom };
            egui::Frame::new().fill(theme::CANVAS).inner_margin(margin)
        };
        let top = egui::Panel::top("top").show_separator_line(false).frame(
            egui::Frame::new().fill(Color32::WHITE).inner_margin(egui::Margin::symmetric(12, 6)),
        );
        let under = top.show(ui, |ui| self.top_bar(ui)).response.rect;
        let bottom = egui::Panel::bottom("bottom").show_separator_line(false);
        bottom.frame(bar(6, 6, 0, 6)).show(ui, |ui| self.bottom_bar(ui));
        if self.is_macro {
            self.chosen_monomer_is_stale();
            let panel = egui::Panel::right("library").show_separator_line(false);
            let panel = panel.resizable(false).exact_size(self.library_width() + 12.0);
            panel.frame(bar(0, 12, 6, 0)).show(ui, |ui| self.library_panel(ui));
        }
        for (left, id) in [(true, "left"), (false, "right")] {
            if self.is_macro && !left {
                continue;
            }
            let panel = if left { egui::Panel::left(id) } else { egui::Panel::right(id) };
            let panel = panel.show_separator_line(false).resizable(false).exact_size(58.0);
            panel.frame(bar(0, 0, 0, 0)).show(ui, |ui| {
                let scroll = egui::ScrollArea::vertical().id_salt(id);
                let hidden = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
                scroll.scroll_bar_visibility(hidden).show(ui, |ui| {
                    let edge = if left { 12 } else { 7 };
                    let margin = egui::Margin { left: edge, right: 0, top: 6, bottom: 6 };
                    egui::Frame::new()
                        .inner_margin(margin)
                        .show(ui, |ui| if left { self.left_bar(ui) } else { self.right_bar(ui) });
                });
            });
        }
        egui::CentralPanel::no_frame().show(ui, |ui| self.canvas_ui(ui));
        // The line below the toolbar, fading out over the canvas.
        for (i, gray) in [235, 239, 242, 246, 248, 250, 251].into_iter().enumerate() {
            let y = under.bottom() + i as f32;
            let row = Rect::from_x_y_ranges(under.x_range(), y..=y + 1.0);
            ui.painter().rect_filled(row, 0.0, Color32::from_gray(gray));
        }

        for request in std::mem::take(&mut self.editor.requests) {
            match request {
                Request::Image(at) => self.place_image(at),
                other => self.dialog = Dialog::from_request(self, other),
            }
        }
        let canvas = self.canvas;
        self.properties_window(ui, canvas);
        self.measure(&ctx);
        dialogs::show(self, &ctx);
        self.closing(&ctx);
    }

    fn title(&self) -> String {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy());
        let mark = if self.has_changes() { "*" } else { "" };
        let program = concat!("Ketcher ", env!("CARGO_PKG_VERSION"));
        name.map_or(program.into(), |n| format!("{mark}{n} - {program}"))
    }
}

impl eframe::App for Ketcher {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
        let title = self.title();
        let id = egui::Id::new("title");
        if ui.data(|d| d.get_temp::<String>(id)).as_ref() != Some(&title) {
            ui.data_mut(|d| d.insert_temp(id, title.clone()));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "settings", &self.settings);
        eframe::set_value(storage, "favorites", &self.panel.favorites);
        storage.set_string("monomers", self.library.own());
        storage.set_string("templates", self.libraries.own().to_string());
    }
}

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

/// Where an atom is on the screen, for tests.
pub fn screen_of_atom(app: &Ketcher, id: Id) -> Pos2 {
    app.to_screen(app.editor.doc.atoms.get(id).map_or(v2(0.0, 0.0), |a| a.pos))
}
