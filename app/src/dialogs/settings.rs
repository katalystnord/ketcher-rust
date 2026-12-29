//! The settings window.

use egui::{Context, Ui, vec2};

use super::parts::{APPLY, Answer, combo, grid, row, window};
use crate::app::Ketcher;
use crate::error::{Error, Result};
use crate::settings::{self, JOURNAL_STYLES, Settings};
use crate::theme;
use crate::view3d;

fn settings_form(ui: &mut Ui, s: &mut Settings, tab: &mut usize, trouble: &mut Option<String>) {
    let names =
        ["General", "Stereochemistry", "Atoms", "Bonds", "Calculations", "3D Viewer", "Debugging"];
    theme::tabs(ui, tab, &names);
    ui.add_space(6.0);
    let flag =
        |ui: &mut Ui, label: &str, v: &mut bool| drop(row(ui, label, |ui| theme::check(ui, v, "")));
    let value = |ui: &mut Ui, label: &str, v: &mut f64, max: f64| {
        row(ui, label, |ui| {
            let step = if max > 50.0 { 0.5 } else { 0.05 };
            ui.add(egui::DragValue::new(v).range(0.1..=max).speed(step).max_decimals(2));
        });
    };
    let paint = |ui: &mut Ui, label: &str, c: &mut [u8; 3]| {
        row(ui, label, |ui| ui.color_edit_button_srgb(c));
    };
    ui.allocate_ui(vec2(480.0, 330.0), |ui| {
        ui.set_min_height(330.0);
        grid(ui, "settings", |ui| match *tab {
            0 => {
                combo(ui, "Reset to Select Tool", &mut s.reset_to_select, &settings::RESET);
                row(ui, "Rotation Step", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut s.rotation_step)
                            .range(1.0..=90.0)
                            .suffix("\u{b0}"),
                    )
                });
                flag(ui, "Show valence warnings", &mut s.show_valence_warnings);
                flag(ui, "Atom coloring", &mut s.atom_coloring);
                value(ui, "Font size, px", &mut s.font_size, 96.0);
                value(ui, "Sub font size, px", &mut s.sub_size, 96.0);
                value(ui, "Reaction component margin size, px", &mut s.component_margin, 1000.0);
                let mut dpi = usize::from(s.high_resolution);
                combo(ui, "Image resolution", &mut dpi, &["Low (72 DPI)", "High (600 DPI)"]);
                s.high_resolution = dpi == 1;
            }
            1 => {
                flag(ui, "Show the Stereo flags", &mut s.stereo_flags);
                combo(
                    ui,
                    "Label display at stereogenic centers",
                    &mut s.stereo_labels,
                    &settings::STEREO_LABELS,
                );
                flag(ui, "Ignore the chiral flag", &mut s.ignore_chiral_flag);
                paint(ui, "Absolute Center Color", &mut s.color_abs);
                paint(ui, "AND Centers Color", &mut s.color_and);
                paint(ui, "OR Centers Color", &mut s.color_or);
                combo(
                    ui,
                    "Color stereogenic centers",
                    &mut s.stereo_colors,
                    &settings::STEREO_COLORS,
                );
                flag(ui, "Fade And/Or center labels", &mut s.fade_stereo_labels);
            }
            2 => {
                flag(ui, "Display carbon explicitly", &mut s.carbon_explicitly);
                flag(ui, "Display charge", &mut s.show_charge);
                flag(ui, "Display valence", &mut s.show_valence);
                combo(ui, "Show hydrogen labels", &mut s.hydrogen_labels, &settings::HYDROGENS);
                combo(ui, "Valence model", &mut s.valence_mode, &settings::VALENCE);
            }
            3 => {
                flag(ui, "Aromatic Bonds as circle", &mut s.aromatic_circle);
                value(ui, "Bond length, px", &mut s.bond_length, 1000.0);
                value(ui, "Bond spacing, % of length", &mut s.bond_spacing, 100.0);
                value(ui, "Bond thickness, px", &mut s.bond_thickness, 96.0);
                value(ui, "Stereo (Wedge) bond width, px", &mut s.stereo_bond_width, 96.0);
                value(ui, "Hash spacing", &mut s.hash_spacing, 96.0);
            }
            4 => {
                flag(ui, "Smart-layout", &mut s.smart_layout);
                flag(ui, "Ignore stereochemistry errors", &mut s.ignore_stereo_errors);
                flag(ui, "Ignore pseudoatoms at mass", &mut s.ignore_pseudoatoms);
                flag(ui, "Add Rsites at mass calculation", &mut s.count_rsites);
                flag(ui, "Add Isotopes at mass calculation", &mut s.count_isotopes);
                flag(ui, "Skip superatoms when aromatizing", &mut s.skip_superatoms);
                flag(ui, "Dearomatize on load", &mut s.dearomatize_on_load);
            }
            5 => {
                combo(ui, "Display mode", &mut s.mode_3d, &view3d::MODES);
                combo(ui, "Background color", &mut s.theme_3d, &view3d::THEMES);
                combo(ui, "Label coloring", &mut s.labels_3d, &view3d::LABELS);
            }
            _ => {
                flag(ui, "Show atom Ids", &mut s.atom_ids);
                flag(ui, "Show bonds Ids", &mut s.bond_ids);
            }
        });
    });
    ui.horizontal(|ui| {
        ui.menu_button("Journal Style", |ui| {
            for style in &JOURNAL_STYLES {
                if ui.button(style.name).clicked() {
                    s.set_style(style);
                }
            }
        });
        if theme::button(ui, "Reset to Default", false, true).clicked() {
            *s = Settings::default();
        }
        if theme::button(ui, "Save Settings...", false, true).clicked() {
            *trouble = save_settings(s).err().map(|e| e.to_string());
        }
        if theme::button(ui, "Load Settings...", false, true).clicked() {
            *trouble = load_settings(s).err().map(|e| e.to_string());
        }
    });
    if let Some(why) = trouble {
        ui.label(egui::RichText::new(why.clone()).color(theme::ERROR));
    }
}

/// Write the settings where the user says. Nothing happens if they say nowhere.
fn save_settings(s: &Settings) -> Result<()> {
    let picked = rfd::FileDialog::new()
        .set_file_name("ketcher-settings.json")
        .add_filter("Settings", &["json"])
        .save_file();
    let Some(path) = picked else { return Ok(()) };
    std::fs::write(&path, s.to_file()).map_err(|e| Error::File(path, e))
}

/// Read settings from a file of Ketcher's, or one of ours.
fn load_settings(s: &mut Settings) -> Result<()> {
    let picked = rfd::FileDialog::new().add_filter("Settings", &["json"]).pick_file();
    let Some(path) = picked else { return Ok(()) };
    let text = std::fs::read_to_string(&path).map_err(|e| Error::File(path, e))?;
    s.from_file(&text)
}

pub(super) fn settings(
    app: &mut Ketcher,
    ctx: &Context,
    form: &mut Settings,
    tab: &mut usize,
    trouble: &mut Option<String>,
) -> bool {
    let answer = window(ctx, "Settings", 520.0, APPLY, true, |ui| {
        settings_form(ui, form, tab, trouble);
        Answer::Stay
    });
    if answer == Answer::Apply {
        app.apply_settings(form.clone());
    }
    answer == Answer::Stay
}
