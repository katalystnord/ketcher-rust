//! What the Settings window changes, kept between runs.

use ketcher_core::scene::{Color, HydrogenLabels, Options, StereoColors, StereoLabels};
use ketcher_core::topology::ValenceMode;
use serde::{Deserialize, Serialize};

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

    /// The style journals of the American Chemical Society ask for, with
    /// Ketcher's numbers, which are in points.
    pub fn set_acs(&mut self) {
        let points = 96.0 / 72.0;
        self.atom_coloring = false;
        self.font_size = 10.0 * points;
        self.sub_size = 10.0 * points;
        self.component_margin = 1.6 * points;
        self.high_resolution = true;
        self.bond_length = 14.4 * points;
        self.bond_spacing = 18.0;
        self.bond_thickness = 0.6 * points;
        self.stereo_bond_width = 2.0 * points;
        self.hash_spacing = 2.5 * points;
    }
}
