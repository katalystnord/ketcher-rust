//! Opening and saving.

use egui::Context;

use super::Dialog;
use super::parts::{Answer, combo, field, grid, window};
use crate::app::Ketcher;
use crate::error::Result;
use crate::worker::Purpose;
use crate::{files, theme};

pub struct SaveForm {
    pub format: usize,
    pub name: String,
    /// The text to save, once it is known.
    pub text: Option<Result<String>>,
    /// The job that makes the text, when Indigo does.
    pub job: Option<u64>,
}

pub(super) fn save(app: &mut Ketcher, ctx: &Context, form: &mut SaveForm) -> bool {
    if form.text.is_none() && form.job.is_none() {
        app.start_preview(form);
    }
    let ready = matches!(form.text, Some(Ok(_)));
    // A template is one structure, drawn out: not a reaction, and not empty.
    let doc = &app.editor.doc;
    let keepable = !doc.atoms.is_empty() && !doc.is_reaction();
    let mut to_templates = false;
    let buttons = &["Save to File...", "Cancel", "<Copy to Clipboard"];
    let ending = files::ending(form.format, app.editor.doc.is_reaction());
    let how = files::SAVES[form.format].2;
    let binary = matches!(how, files::Save::Png | files::Save::Pdf);
    let answer = window(ctx, "Save Structure", 560.0, buttons, ready, |ui| {
        grid(ui, "save", |ui| {
            let named = !form.name.is_empty();
            field(ui, "File name", &mut form.name, named);
            let before = form.format;
            combo(
                ui,
                "File format",
                &mut form.format,
                &files::SAVES.iter().map(|s| s.0).collect::<Vec<_>>(),
            );
            if before != form.format {
                (form.text, form.job) = (None, None);
            }
        });
        match &form.text {
            None => drop(ui.spinner()),
            Some(Err(e)) => drop(ui.colored_label(theme::ERROR, e.to_string())),
            Some(Ok(t)) if !binary => {
                egui::ScrollArea::both().max_height(300.0).show(ui, |ui| {
                    let mut t = t.as_str();
                    let edit = egui::TextEdit::multiline(&mut t).code_editor();
                    ui.add(edit.desired_width(600.0).desired_rows(14));
                });
            }
            Some(Ok(_)) if how == files::Save::Pdf => {
                ui.label("A page of the size of the drawing, sharp at any size.");
            }
            Some(Ok(_)) => {
                let dpi = app.settings.image_dpi();
                ui.label(format!("An image on white, at {dpi} dots per inch."));
            }
        }
        if theme::button(ui, "Save to Templates", false, keepable).clicked() && keepable {
            to_templates = true;
        }
        Answer::Stay
    });
    if to_templates {
        let name = form.name.clone();
        let one = Dialog::SaveTemplate { name, atom: None, bond: None, trouble: None };
        app.dialog = Some(one);
        return false;
    }
    let (copy, write) = (answer == Answer::Other, answer == Answer::Apply);
    if copy && binary {
        app.copy_image();
    } else if copy && let Some(Ok(t)) = &form.text {
        ctx.copy_text(t.clone());
    }
    if write && let Some(Ok(t)) = &form.text {
        let saved = app.save_file_dialog(&form.name, ending, form.format, t);
        return !saved && app.dialog.is_none();
    }
    answer != Answer::Cancel
}

pub(super) fn open(app: &mut Ketcher, ctx: &Context, text: &mut String, kind: &mut usize) -> bool {
    let mut from_file = false;
    let buttons = &["Add to Canvas", "Cancel", "<Open as New Project"];
    let answer = window(ctx, "Open Structure", 520.0, buttons, !text.trim().is_empty(), |ui| {
        from_file = theme::button(ui, "Open from File...", false, true).clicked();
        ui.label("or paste text: SMILES, InChI, Molfile, KET, HELM and others");
        combo(ui, "Format", kind, &files::OPENS.map(|o| o.0));
        egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
            let edit = egui::TextEdit::multiline(text).code_editor();
            ui.add(edit.desired_width(496.0).desired_rows(12));
        });
        Answer::Stay
    });
    let new = answer == Answer::Other;
    if from_file {
        app.open_file_dialog();
        return false;
    }
    if new || answer == Answer::Apply {
        let purpose = if new { Purpose::Open } else { Purpose::Insert };
        match files::OPENS[*kind].1 {
            None => app.read(text.as_bytes(), purpose),
            Some(input) => app.read_as(text.trim().into(), input, purpose),
        }
    }
    // Reading may have put up a message.
    if app.dialog.is_some() {
        return false;
    }
    answer == Answer::Stay && !new
}
