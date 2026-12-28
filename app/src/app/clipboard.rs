//! Copy and paste.

use egui::Context;
use ketcher_core::editor::Tool;
use ketcher_core::ket;
use ketcher_core::model::Struct;
use ketcher_indigo::{Format, Input};
use std::rc::Rc;

use super::Ketcher;
use crate::files;
use crate::worker::{Output, Purpose};

/// The picture last copied, and what it shows.
pub(super) struct OwnPicture {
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

impl Ketcher {
    /// The selection, or everything when nothing is selected.
    pub(crate) fn chosen_part(&self) -> Struct {
        let e = &self.editor;
        if e.selection.is_empty() { e.doc.clone() } else { e.doc.copy(&e.selection) }
    }

    pub(super) fn copy(&mut self, ctx: &Context, cut: bool) {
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

    pub(super) fn insert(&mut self, part: Struct) {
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
    pub(super) fn paste_own_picture(&mut self) -> bool {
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
}
