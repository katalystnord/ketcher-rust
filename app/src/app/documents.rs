//! Reading and writing files, and what Indigo sends back.

use std::path::Path;

use ketcher_core::geom::Vec2;
use ketcher_core::ket;
use ketcher_core::model::{Image, Struct};
use ketcher_indigo::{Action, Input};

use super::Ketcher;
use crate::dialogs::{self, Dialog, SaveForm, SlidesForm};
use crate::error::{Error, Result};
use crate::files::{self, Read, Save};
use crate::names;
use crate::slides;
use crate::worker::{Output, Purpose};

fn is_slides(d: &mut Dialog) -> bool {
    matches!(d, Dialog::Slides(_))
}

impl Ketcher {
    /// Read text or a file; the structure arrives now or when Indigo is done.
    pub fn read(&mut self, bytes: &[u8], purpose: Purpose) {
        match files::read(bytes) {
            Read::Done(s) => self.arrived(*s, &purpose),
            Read::Part(s, missing) => {
                self.arrived(*s, &purpose);
                self.say("Not everything could be read", missing);
            }
            Read::Failed(e) => {
                self.opening = None;
                self.say("Cannot read this", e.to_string());
            }
            Read::Engine { text, input, layout } => {
                let set = self.settings.engine();
                self.worker.run(purpose, move |e| {
                    // Names go first: Indigo takes "aspirin" for SMILES, while no
                    // SMILES is a name.
                    let named = layout.then(|| names::open(e, &text, &set));
                    if let Some(Ok(ket)) = named {
                        return Ok(Output::Text(ket));
                    }
                    match (e.open(&text, input, layout, &set), named) {
                        (Err(ketcher_indigo::Error::Word), Some(Err(why))) => Err(why),
                        (read, _) => read.map(Output::Text).map_err(Error::Engine),
                    }
                });
            }
        }
    }

    /// Have Indigo draw what a name stands for. Returns the number of the job.
    pub(crate) fn read_name(&mut self, name: &str) -> u64 {
        let (name, set) = (name.to_string(), self.settings.engine());
        self.worker.run(Purpose::Named, move |e| names::open(e, &name, &set).map(Output::Text))
    }

    /// Read text whose format cannot be told from what it looks like.
    pub fn read_as(&mut self, text: String, input: Input, purpose: Purpose) {
        let set = self.settings.engine();
        self.worker.run(purpose, move |e| e.open(&text, input, false, &set).map(Output::Text));
    }

    pub(crate) fn arrived(&mut self, s: Struct, purpose: &Purpose) {
        if *purpose == Purpose::Insert {
            return self.insert(s);
        }
        // A file gives the window its name once it has been read.
        if let Some(path) = self.opening.take() {
            self.path = Some(path);
        }
        // Undo brings back what was there before.
        self.editor.edit(|doc| *doc = s.clone());
        self.editor.selection.clear();
        self.saved = s;
        self.center_soon = true;
    }

    pub fn open_path(&mut self, path: &Path) {
        let has_slides = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pptx"));
        match std::fs::read(path) {
            Ok(bytes) if has_slides => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.open_slides(&name, &bytes);
            }
            Ok(bytes) => {
                self.opening = Some(path.into());
                self.read(&bytes, Purpose::Open);
            }
            Err(e) => self.say("Cannot open this file", Error::File(path.into(), e).to_string()),
        }
    }

    pub fn open_slides(&mut self, name: &str, bytes: &[u8]) {
        match slides::structures(bytes) {
            Ok(files) => {
                let form = SlidesForm::new(name.into(), files);
                self.dialog = Some(Dialog::Slides(Box::new(form)));
            }
            Err(e) => self.say("Cannot open this file", e.to_string()),
        }
    }

    /// Have Indigo read one of the structures. Returns the number of the job.
    pub(crate) fn read_slide(&mut self, cdx: &[u8]) -> u64 {
        let (text, set) = (files::to_base64(cdx), self.settings.engine());
        self.worker
            .run(Purpose::Slide, move |e| e.open(&text, Input::Auto, false, &set).map(Output::Text))
    }

    pub fn open_file_dialog(&mut self) {
        let all = [
            "ket", "mol", "rxn", "sdf", "rdf", "smi", "smiles", "cxsmi", "smarts", "inchi", "cml",
            "cdxml", "cdx", "sk2", "pptx", "fasta", "fas", "fa", "helm", "idt", "seq", "biln",
            "txt",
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
            Save::Png | Save::Pdf | Save::Engine(ketcher_indigo::Format::CdxBase64) => {
                files::from_base64(text)
            }
            _ => Some(text.as_bytes().to_vec()),
        };
        let result = bytes
            .ok_or_else(|| std::io::Error::other("it could not be encoded"))
            .and_then(|b| std::fs::write(&path, b));
        match result {
            Ok(()) => {
                if matches!(how, Save::Ket | Save::Mol | Save::Engine(_)) {
                    self.saved = self.editor.doc.clone();
                    self.path = Some(path);
                }
                true
            }
            Err(e) => {
                self.say("Cannot save this file", Error::File(path, e).to_string());
                false
            }
        }
    }

    /// Make the text for the Save window.
    pub fn start_preview(&mut self, form: &mut SaveForm) {
        let doc = &self.editor.doc;
        form.text = Some(match files::SAVES[form.format].2 {
            _ if doc.is_empty() => Err(Error::EmptyCanvas),
            Save::Ket => Ok(ket::write(doc)),
            Save::Svg => Ok(ketcher_core::svg::export(doc, &self.editor.options, 10.0)),
            Save::Png => {
                let dpi = self.settings.image_dpi() as f32;
                files::picture(doc, &self.editor.options, dpi)
                    .and_then(|(size, pixels)| files::png(size, &pixels, dpi))
                    .map(|b| files::to_base64(&b))
                    .ok_or(Error::Image)
            }
            Save::Pdf => files::pdf(doc, &self.editor.options)
                .map(|b| files::to_base64(&b))
                .ok_or(Error::Pdf),
            how => {
                let own = if how == Save::Mol { files::write_mol(doc) } else { None };
                if let Some(text) = own {
                    Ok(text)
                } else {
                    let format = match how {
                        Save::Engine(f) => f,
                        _ => ketcher_indigo::Format::MolV2000,
                    };
                    let text = files::for_engine(doc);
                    let set = self.settings.engine();
                    self.preview = self.worker.run(Purpose::Preview, move |e| {
                        let input = ketcher_indigo::Input::Auto;
                        e.convert(&text, input, format, &set).map(Output::Text)
                    });
                    form.job = Some(self.preview);
                    form.text = None;
                    return;
                }
            }
        });
    }

    pub(super) fn place_image(&mut self, at: Vec2) {
        let picked = rfd::FileDialog::new()
            .add_filter("Images", &["png", "svg", "jpg", "jpeg", "bmp"])
            .pick_file();
        let Some(path) = picked else { return };
        match std::fs::read(&path) {
            Ok(bytes) => self.add_image(&bytes, at),
            Err(e) => self.say("Cannot open this file", Error::File(path, e).to_string()),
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

    /// Show every monomer as the atoms it is made of, or as itself again.
    /// Indigo works out where the atoms go, so they do not sit on top of one
    /// another; folding them away again needs no engine.
    pub(super) fn expand_monomers(&mut self) {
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
        let (ket, set) = (ket::write(&self.editor.doc.without_held()), self.settings.engine());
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
        let (ket, set) = (ket::write(&self.editor.doc.without_held()), self.settings.engine());
        let purpose = Purpose::Replace { rescale: action == Action::Layout };
        let job =
            self.worker.run(purpose, move |e| e.transform(&ket, &action, &set).map(Output::Text));
        self.pending = Some((job, self.editor.revision));
    }

    pub(super) fn finished(&mut self, id: u64, purpose: Purpose, result: Result<Output>) {
        match (purpose, result) {
            (Purpose::Preview, r) => {
                if let Some(Dialog::Save(form)) = &mut self.dialog
                    && form.job == Some(id)
                {
                    form.job = None;
                    form.text = Some(r.map(|o| match o {
                        Output::Text(t) => t,
                        _ => String::new(),
                    }));
                }
            }
            (Purpose::Smiles, result) => {
                if let Some(Dialog::Values { names, .. }) = &mut self.dialog {
                    let found = if let Ok(Output::Smiles(all)) = result { all } else { Vec::new() };
                    names.arrived(id, found);
                }
            }
            (purpose @ (Purpose::Slide | Purpose::Named), result) => {
                let read = match result {
                    Ok(Output::Text(t)) => ket::read(&t).map_err(Error::Ket),
                    Ok(_) => return,
                    Err(e) => Err(e),
                };
                if let (Purpose::Named, Some(Dialog::Name(form))) = (&purpose, &mut self.dialog) {
                    form.arrived(&self.editor.options, id, read);
                } else if let Some(Dialog::Slides(mut form)) = self.dialog.take_if(is_slides) {
                    form.arrived(self, id, read);
                    self.dialog = Some(Dialog::Slides(form));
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
                            s.keep_brackets(&self.editor.doc);
                            s.keep_stereo(&self.editor.doc);
                            s.put_held_back(&self.editor.doc);
                            self.editor.edit(|doc| *doc = s);
                            self.editor.selection.clear();
                            self.center_soon = rescale || self.is_macro;
                        }
                        Err(e) => self.say("Indigo", e.to_string()),
                    },
                    Ok(_) => {}
                    Err(e) => self.say("Indigo", e.to_string()),
                }
            }
            (purpose, Ok(Output::Text(text))) => match ket::read(&text) {
                Ok(s) => self.arrived(s, &purpose),
                Err(e) => {
                    self.opening = None;
                    self.say("Cannot read this", e.to_string());
                }
            },
            (purpose, Err(e)) => {
                if purpose == Purpose::Open {
                    self.opening = None;
                }
                self.say("Indigo", e.to_string());
            }
            _ => {}
        }
    }
}
