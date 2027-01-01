//! What the Settings window changes, kept between runs.

use ketcher_core::scene::{Color, HydrogenLabels, Options, StereoColors, StereoLabels};
use ketcher_core::topology::ValenceMode;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::view3d::Look;

pub const RESET: [&str; 3] = ["Auto-Select On", "Auto-Select After Paste", "Manual Select"];
pub const HYDROGENS: [&str; 5] = ["Off", "Hetero", "Terminal", "Terminal and Hetero", "On"];
pub const STEREO_LABELS: [&str; 4] = ["IUPAC style", "Classic", "On", "Off"];
pub const STEREO_COLORS: [&str; 4] = ["Labels Only", "Bonds Only", "Labels And Bonds", "Off"];
pub const VALENCE: [&str; 3] = ["BIOVIA 2009", "BIOVIA 2017", "Default"];

/// One format at a time: programs that are offered several often take the wrong one.
pub const COPY: [(&str, &str); 4] = [
    ("PNG", "PNG (image)"),
    ("SVG", "SVG (vector image)"),
    ("Molfile", "Molfile (chemical text)"),
    ("SMILES", "SMILES (chemical text)"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub reset_to_select: usize,
    pub rotation_step: f64,
    pub show_valence_warnings: bool,
    pub atom_coloring: bool,
    pub font_size: f64,
    pub sub_size: f64,
    pub carbon_explicitly: bool,
    pub show_charge: bool,
    pub show_valence: bool,
    pub hydrogen_labels: usize,
    pub aromatic_circle: bool,
    /// Percent of the bond length.
    pub bond_spacing: f64,
    pub bond_thickness: f64,
    pub stereo_bond_width: f64,
    pub bond_length: f64,
    pub hash_spacing: f64,
    pub high_resolution: bool,
    pub stereo_flags: bool,
    pub stereo_labels: usize,
    pub stereo_colors: usize,
    pub color_abs: Color,
    pub color_and: Color,
    pub color_or: Color,
    pub fade_stereo_labels: bool,
    pub ignore_chiral_flag: bool,
    pub component_margin: f64,
    pub valence_mode: usize,
    pub smart_layout: bool,
    pub ignore_stereo_errors: bool,
    pub ignore_pseudoatoms: bool,
    pub count_rsites: bool,
    pub count_isotopes: bool,
    pub skip_superatoms: bool,
    pub dearomatize_on_load: bool,
    pub atom_ids: bool,
    pub bond_ids: bool,
    pub mode_3d: usize,
    pub theme_3d: usize,
    pub labels_3d: usize,
    /// What Copy puts on the clipboard, by its place in [`COPY`].
    pub copy_format: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            reset_to_select: 1,
            rotation_step: 15.0,
            show_valence_warnings: true,
            atom_coloring: true,
            font_size: 13.0,
            sub_size: 13.0,
            carbon_explicitly: false,
            show_charge: true,
            show_valence: true,
            hydrogen_labels: 3,
            aromatic_circle: true,
            bond_spacing: 15.0,
            bond_thickness: 2.0,
            stereo_bond_width: 6.0,
            bond_length: 40.0,
            hash_spacing: 1.2,
            high_resolution: false,
            stereo_flags: true,
            stereo_labels: 0,
            stereo_colors: 0,
            color_abs: [255, 0, 0],
            color_and: [0, 0, 205],
            color_or: [34, 139, 34],
            fade_stereo_labels: true,
            ignore_chiral_flag: false,
            component_margin: 20.0,
            valence_mode: 2,
            smart_layout: true,
            ignore_stereo_errors: true,
            ignore_pseudoatoms: false,
            count_rsites: true,
            count_isotopes: true,
            skip_superatoms: true,
            dearomatize_on_load: false,
            atom_ids: false,
            bond_ids: false,
            mode_3d: 0,
            theme_3d: 0,
            labels_3d: 1,
            copy_format: 0,
        }
    }
}

impl Settings {
    pub fn options(&self) -> Options {
        use HydrogenLabels as H;
        let pick = |i: usize, n: usize| i.min(n - 1);
        Options {
            scale: self.bond_length,
            font_size: self.font_size,
            sub_size: self.sub_size,
            bond_space: self.bond_length * self.bond_spacing / 100.0,
            bond_thickness: self.bond_thickness,
            stereo_bond: self.stereo_bond_width,
            hash_spacing: self.hash_spacing,
            atom_coloring: self.atom_coloring,
            valence_warnings: self.show_valence_warnings,
            carbon_explicitly: self.carbon_explicitly,
            show_charge: self.show_charge,
            show_valence: self.show_valence,
            hydrogen_labels: [H::Off, H::Hetero, H::Terminal, H::TerminalAndHetero, H::On]
                [pick(self.hydrogen_labels, 5)],
            aromatic_circle: self.aromatic_circle,
            stereo_flags: self.stereo_flags,
            stereo_labels: [
                StereoLabels::Iupac,
                StereoLabels::Classic,
                StereoLabels::On,
                StereoLabels::Off,
            ][pick(self.stereo_labels, 4)],
            stereo_colors: [
                StereoColors::LabelsOnly,
                StereoColors::BondsOnly,
                StereoColors::LabelsAndBonds,
                StereoColors::Off,
            ][pick(self.stereo_colors, 4)],
            fade_stereo_labels: self.fade_stereo_labels,
            ignore_chiral_flag: self.ignore_chiral_flag,
            color_abs: self.color_abs,
            color_and: self.color_and,
            color_or: self.color_or,
            atom_ids: self.atom_ids,
            bond_ids: self.bond_ids,
            valence_mode: if self.valence_mode == 1 {
                ValenceMode::Biovia2017
            } else {
                // The 2009 rules differ in Indigo only.
                ValenceMode::Default
            },
            snake: false,
            sequence: false,
            line: ketcher_core::scene::LINE,
        }
    }

    pub fn look_3d(&self) -> Look {
        Look { mode: self.mode_3d, dark: self.theme_3d == 1, labels: self.labels_3d }
    }

    pub fn image_dpi(&self) -> u32 {
        if self.high_resolution { 600 } else { 72 }
    }

    /// Settings Indigo is given with every call, by its own names.
    pub fn engine(&self) -> Vec<(String, String)> {
        let modes = ["biovia-2009", "biovia-2017", "default"];
        let mut out: Vec<(String, String)> = [
            ("smart-layout", self.smart_layout),
            ("ignore-stereochemistry-errors", self.ignore_stereo_errors),
            ("mass-skip-error-on-pseudoatoms", self.ignore_pseudoatoms),
            ("gross-formula-add-rsites", self.count_rsites),
            ("gross-formula-add-isotopes", self.count_isotopes),
            ("aromatize-skip-superatoms", self.skip_superatoms),
            ("dearomatize-on-load", self.dearomatize_on_load),
            ("ignore-no-chiral-flag", self.ignore_chiral_flag),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .to_vec();
        out.push(("valence-mode".into(), modes[self.valence_mode.min(2)].into()));
        out.push(("bond-length".into(), self.bond_length.to_string()));
        out.push(("reaction-component-margin-size".into(), self.component_margin.to_string()));
        out
    }

    /// The zoom at which bonds are at least as long on the screen as usual.
    /// Journals ask for bonds so short that they are hard to draw at 100%.
    pub fn usual_zoom(&self) -> f32 {
        (Settings::default().bond_length / self.bond_length).clamp(1.0, 5.0) as f32
    }

    /// Take on a journal's drawing style.
    pub fn set_style(&mut self, style: &JournalStyle) {
        let points = 96.0 / 72.0;
        self.atom_coloring = false;
        self.font_size = style.label_size * points;
        // Smaller, or charges and counts cover bonds this short.
        self.sub_size = 0.75 * style.label_size * points;
        self.component_margin = style.margin_width * points;
        self.high_resolution = true;
        self.bond_length = style.bond_length * points;
        self.bond_spacing = style.bond_spacing;
        self.bond_thickness = style.line_width * points;
        self.stereo_bond_width = style.bold_width * points;
        self.hash_spacing = style.hash_spacing * points;
    }
}

/// Drawing settings of a journal, in points.
pub struct JournalStyle {
    pub name: &'static str,
    label_size: f64,
    margin_width: f64,
    bond_length: f64,
    /// Percentage of the bond length.
    bond_spacing: f64,
    line_width: f64,
    bold_width: f64,
    hash_spacing: f64,
}

/// ACS is Ketcher's own. The others are those of the ChemDraw 17.1 user guide,
/// "Document Settings"; for RSC, the label size is that of the current author
/// guidelines on rsc.org. Nature's are from its "Style guide for chemical
/// structures", which gives them in centimeters. Slide is BondSmith's.
pub const JOURNAL_STYLES: [JournalStyle; 6] = [
    JournalStyle {
        name: "ACS",
        label_size: 10.0,
        margin_width: 1.6,
        bond_length: 14.4,
        bond_spacing: 18.0,
        line_width: 0.6,
        bold_width: 2.0,
        hash_spacing: 2.5,
    },
    JournalStyle {
        name: "RSC",
        label_size: 7.0,
        margin_width: 1.25,
        bond_length: 12.2,
        bond_spacing: 20.0,
        line_width: 0.5,
        bold_width: 1.6,
        hash_spacing: 1.76,
    },
    JournalStyle {
        name: "Wiley",
        label_size: 12.0,
        margin_width: 2.0,
        bond_length: 17.0,
        bond_spacing: 18.0,
        line_width: 0.75,
        bold_width: 2.6,
        hash_spacing: 2.6,
    },
    JournalStyle {
        name: "Thieme",
        label_size: 10.0,
        margin_width: 1.3,
        bond_length: 17.0,
        bond_spacing: 18.0,
        line_width: 0.8,
        bold_width: 2.0,
        hash_spacing: 2.5,
    },
    JournalStyle {
        name: "Nature",
        label_size: 6.0,
        margin_width: 1.19,
        bond_length: 10.8,
        bond_spacing: 18.0,
        line_width: 0.6,
        bold_width: 1.56,
        hash_spacing: 1.7,
    },
    JournalStyle {
        name: "Slide",
        label_size: 16.0,
        margin_width: 2.4,
        bond_length: 24.0,
        bond_spacing: 20.0,
        line_width: 1.4,
        bold_width: 4.0,
        hash_spacing: 3.5,
    },
];

// ---- settings as a file ----
//
// Written with the names Ketcher itself uses in ketcher-settings.json, so a
// file moves between Ketcher and this program either way.

/// Ketcher's own words for each setting that is a choice from a list.
const RESET_PASTE: &str = "paste";
const HYDROGEN_WAYS: [&str; 5] = ["off", "Hetero", "Terminal", "Terminal and Hetero", "all"];
const LABEL_WAYS: [&str; 4] = ["Iupac", "Classic", "On", "Off"];
const COLOR_WAYS: [&str; 4] = ["LabelsOnly", "BondsOnly", "LabelsAndBonds", "Off"];
const VALENCE_WAYS: [&str; 3] = ["biovia-2009", "biovia-2017", "default"];
const MODE_WAYS: [&str; 3] = ["LN", "BS", "LC"];
const THEME_WAYS: [&str; 2] = ["light", "dark"];
const LABEL_3D_WAYS: [&str; 4] = ["no", "bright", "blackAndWhite", "black"];

fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn un_hex(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 {
        return None;
    }
    // `get`, since a letter of several bytes cannot be cut in two.
    let part = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

impl Settings {
    /// The settings as Ketcher writes them to a file.
    pub fn to_file(&self) -> String {
        use serde_json::{Value, json};
        let mut all = serde_json::Map::new();
        let mut put = |key: &str, value: Value| {
            all.insert(key.to_string(), value);
        };
        let word = |ways: &[&str], at: usize| json!(ways.get(at).copied().unwrap_or(ways[0]));
        put(
            "resetToSelect",
            match self.reset_to_select {
                0 => json!(true),
                1 => json!(RESET_PASTE),
                _ => json!(false),
            },
        );
        put("rotationStep", json!(self.rotation_step));
        put("showValenceWarnings", json!(self.show_valence_warnings));
        put("atomColoring", json!(self.atom_coloring));
        put("fontsz", json!(self.font_size));
        put("fontszsub", json!(self.sub_size));
        put("carbonExplicitly", json!(self.carbon_explicitly));
        put("showCharge", json!(self.show_charge));
        put("showValence", json!(self.show_valence));
        put("showHydrogenLabels", word(&HYDROGEN_WAYS, self.hydrogen_labels));
        put("aromaticCircle", json!(self.aromatic_circle));
        put("bondSpacing", json!(self.bond_spacing));
        put("bondThickness", json!(self.bond_thickness));
        put("stereoBondWidth", json!(self.stereo_bond_width));
        put("bondLength", json!(self.bond_length));
        put("hashSpacing", json!(self.hash_spacing));
        put("imageResolution", json!(if self.high_resolution { "600" } else { "72" }));
        put("showStereoFlags", json!(self.stereo_flags));
        put("stereoLabelStyle", word(&LABEL_WAYS, self.stereo_labels));
        put("colorStereogenicCenters", word(&COLOR_WAYS, self.stereo_colors));
        put("colorOfAbsoluteCenters", json!(hex(self.color_abs)));
        put("colorOfAndCenters", json!(hex(self.color_and)));
        put("colorOfOrCenters", json!(hex(self.color_or)));
        put("autoFadeOfStereoLabels", json!(self.fade_stereo_labels));
        put("ignoreChiralFlag", json!(self.ignore_chiral_flag));
        put("reactionComponentMarginSize", json!(self.component_margin));
        put("valence-mode", word(&VALENCE_WAYS, self.valence_mode));
        put("smart-layout", json!(self.smart_layout));
        put("ignore-stereochemistry-errors", json!(self.ignore_stereo_errors));
        put("mass-skip-error-on-pseudoatoms", json!(self.ignore_pseudoatoms));
        put("gross-formula-add-rsites", json!(self.count_rsites));
        put("gross-formula-add-isotopes", json!(self.count_isotopes));
        put("aromatize-skip-superatoms", json!(self.skip_superatoms));
        put("dearomatize-on-load", json!(self.dearomatize_on_load));
        put("showAtomIds", json!(self.atom_ids));
        put("showBondIds", json!(self.bond_ids));
        put("miewMode", word(&MODE_WAYS, self.mode_3d));
        put("miewTheme", word(&THEME_WAYS, self.theme_3d));
        put("miewAtomLabel", word(&LABEL_3D_WAYS, self.labels_3d));
        // Ketcher has no such setting; it leaves what it does not know alone.
        put("copyFormat", json!(COPY[self.copy_format.min(3)].0));
        serde_json::to_string_pretty(&Value::Object(all)).unwrap_or_default()
    }

    /// Take in a settings file. Anything it does not mention stays as it is.
    pub fn from_file(&mut self, text: &str) -> Result<()> {
        let all: serde_json::Value =
            serde_json::from_str(text).map_err(|e| Error::Settings(Some(e)))?;
        let Some(all) = all.as_object() else {
            return Err(Error::Settings(None));
        };
        let flag = |key: &str, to: &mut bool| {
            if let Some(v) = all.get(key).and_then(serde_json::Value::as_bool) {
                *to = v;
            }
        };
        let number = |key: &str, to: &mut f64| {
            if let Some(v) = all.get(key).and_then(serde_json::Value::as_f64) {
                *to = v;
            }
        };
        let choice = |key: &str, ways: &[&str], to: &mut usize| {
            let said = all.get(key).and_then(serde_json::Value::as_str);
            if let Some(at) = said.and_then(|s| ways.iter().position(|w| *w == s)) {
                *to = at;
            }
        };
        let color = |key: &str, to: &mut Color| {
            if let Some(c) = all.get(key).and_then(serde_json::Value::as_str).and_then(un_hex) {
                *to = c;
            }
        };
        match all.get("resetToSelect") {
            Some(serde_json::Value::Bool(true)) => self.reset_to_select = 0,
            Some(serde_json::Value::Bool(false)) => self.reset_to_select = 2,
            Some(serde_json::Value::String(s)) if s == RESET_PASTE => self.reset_to_select = 1,
            _ => {}
        }
        number("rotationStep", &mut self.rotation_step);
        flag("showValenceWarnings", &mut self.show_valence_warnings);
        flag("atomColoring", &mut self.atom_coloring);
        number("fontsz", &mut self.font_size);
        number("fontszsub", &mut self.sub_size);
        flag("carbonExplicitly", &mut self.carbon_explicitly);
        flag("showCharge", &mut self.show_charge);
        flag("showValence", &mut self.show_valence);
        choice("showHydrogenLabels", &HYDROGEN_WAYS, &mut self.hydrogen_labels);
        flag("aromaticCircle", &mut self.aromatic_circle);
        number("bondSpacing", &mut self.bond_spacing);
        number("bondThickness", &mut self.bond_thickness);
        number("stereoBondWidth", &mut self.stereo_bond_width);
        number("bondLength", &mut self.bond_length);
        number("hashSpacing", &mut self.hash_spacing);
        if let Some(dpi) = all.get("imageResolution").and_then(serde_json::Value::as_str) {
            self.high_resolution = dpi == "600";
        }
        flag("showStereoFlags", &mut self.stereo_flags);
        choice("stereoLabelStyle", &LABEL_WAYS, &mut self.stereo_labels);
        choice("colorStereogenicCenters", &COLOR_WAYS, &mut self.stereo_colors);
        color("colorOfAbsoluteCenters", &mut self.color_abs);
        color("colorOfAndCenters", &mut self.color_and);
        color("colorOfOrCenters", &mut self.color_or);
        flag("autoFadeOfStereoLabels", &mut self.fade_stereo_labels);
        flag("ignoreChiralFlag", &mut self.ignore_chiral_flag);
        number("reactionComponentMarginSize", &mut self.component_margin);
        choice("valence-mode", &VALENCE_WAYS, &mut self.valence_mode);
        flag("smart-layout", &mut self.smart_layout);
        flag("ignore-stereochemistry-errors", &mut self.ignore_stereo_errors);
        flag("mass-skip-error-on-pseudoatoms", &mut self.ignore_pseudoatoms);
        flag("gross-formula-add-rsites", &mut self.count_rsites);
        flag("gross-formula-add-isotopes", &mut self.count_isotopes);
        flag("aromatize-skip-superatoms", &mut self.skip_superatoms);
        flag("dearomatize-on-load", &mut self.dearomatize_on_load);
        flag("showAtomIds", &mut self.atom_ids);
        flag("showBondIds", &mut self.bond_ids);
        choice("miewMode", &MODE_WAYS, &mut self.mode_3d);
        choice("miewTheme", &THEME_WAYS, &mut self.theme_3d);
        choice("miewAtomLabel", &LABEL_3D_WAYS, &mut self.labels_3d);
        let formats = COPY.map(|c| c.0);
        choice("copyFormat", &formats, &mut self.copy_format);
        self.keep_to_limits();
        Ok(())
    }

    /// Bring every number within the limits Ketcher has for it. A file may say
    /// anything, and what it says is kept for the next start.
    pub fn keep_to_limits(&mut self) {
        let usual = Settings::default();
        for (value, usual, least, most) in [
            (&mut self.rotation_step, usual.rotation_step, 1.0, 90.0),
            (&mut self.font_size, usual.font_size, 0.1, 96.0),
            (&mut self.sub_size, usual.sub_size, 0.1, 96.0),
            (&mut self.bond_spacing, usual.bond_spacing, 1.0, 100.0),
            (&mut self.bond_thickness, usual.bond_thickness, 0.1, 96.0),
            (&mut self.stereo_bond_width, usual.stereo_bond_width, 0.1, 96.0),
            (&mut self.bond_length, usual.bond_length, 0.1, 1000.0),
            (&mut self.hash_spacing, usual.hash_spacing, 0.1, 1000.0),
            (&mut self.component_margin, usual.component_margin, 0.1, 1000.0),
        ] {
            *value = if value.is_finite() { value.clamp(least, most) } else { usual };
        }
    }
}
