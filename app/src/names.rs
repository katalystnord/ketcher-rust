//! Chemical names: structures from them, and names for structures.
//!
//! The names come from nazuchem, a port of OPSIN and openclatura. It knows
//! systematic names and some old ones; a table has the everyday ones it lacks.

use std::collections::BTreeSet;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use ketcher_core::model::Struct;
use ketcher_indigo::{Engine, Input, Settings};
use nazuchem::{Budget, s2n};

use crate::error::{Error, Result};
use crate::theme;

/// Names and SMILES, in lines. The structures are from PubChem.
pub const EVERYDAY: &str = include_str!("../data/everyday-names.tsv");

/// Names to offer while one is typed, the best known ones first.
pub const KNOWN: &str = include_str!("../data/hints.txt");

/// Known names that go on from what was typed, then those with a later word or
/// part that does.
pub fn hints(typed: &str, most: usize) -> Vec<&'static str> {
    let typed = typed.trim().to_ascii_lowercase();
    if typed.is_empty() {
        return Vec::new();
    }
    // At the start, at the start of a word, or nowhere.
    let place = |name: &str| {
        let name = name.to_ascii_lowercase();
        let mut found = name.match_indices(&typed).map(|(i, _)| i);
        match found.next()? {
            0 => Some(0),
            i => std::iter::once(i)
                .chain(found)
                .any(|i| !name.as_bytes()[i - 1].is_ascii_alphanumeric())
                .then_some(1),
        }
    };
    let mut all: Vec<_> = KNOWN.lines().filter_map(|n| Some((place(n)?, n))).collect();
    // Keeps the order of the list within both.
    all.sort_by_key(|(place, _)| *place);
    all.into_iter().take(most).map(|(_, n)| n).collect()
}

/// The structure that a name stands for, as SMILES.
pub fn to_smiles(name: &str) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let everyday = EVERYDAY.lines().filter_map(|l| l.split_once('\t'));
    if let Some((_, smiles)) = everyday.into_iter().find(|(n, _)| n.eq_ignore_ascii_case(&name)) {
        return Ok(smiles.into());
    }
    match nazuchem::name_to_smiles(&name) {
        // Brackets of a polymer, without the letter that goes with them.
        Ok(smiles) => Ok(smiles.replace("::ht", ":n:ht")),
        Err(e) => {
            let text = e.to_string();
            let part = text.rsplit_once("The following was not parseable: ").map(|p| p.1.trim());
            Err(Error::Name(part.filter(|p| !p.is_empty() && *p != name).map(Into::into)))
        }
    }
}

/// Draw the structure that a name stands for, as KET.
pub fn open(engine: &Engine, name: &str, set: &Settings) -> Result<String> {
    Ok(engine.open(&to_smiles(name)?, Input::Auto, true, set)?)
}

/// What has a name of its own: each molecule, and all ions together.
pub fn parts(s: &Struct) -> Vec<Struct> {
    let mut all = s.components();
    let charge = |part: &BTreeSet<_>| -> i32 {
        part.iter().filter_map(|a| s.atoms.get(*a)).map(|a| a.charge).sum()
    };
    let ions: Vec<_> = all.extract_if(.., |p| charge(p) != 0).collect();
    if ions.iter().map(charge).sum::<i32>() == 0 {
        let together: BTreeSet<_> = ions.into_iter().flatten().collect();
        all.extend((!together.is_empty()).then_some(together));
    } else {
        all.extend(ions);
    }
    all.sort();
    all.iter().map(|part| s.subset(part).0).collect()
}

/// What the stereocenters that are drawn stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mixture {
    /// What is drawn.
    No,
    /// That and its mirror image.
    Racemate,
    /// That or its mirror image.
    Either,
    /// Several groups of centers, for which names have no short form.
    Groups,
}

impl Mixture {
    pub fn of(s: &Struct) -> Mixture {
        let labels: BTreeSet<_> =
            s.atoms.values().filter_map(|a| a.stereo_label.as_deref()).collect();
        let mut labels = labels.into_iter();
        match (labels.next(), labels.next()) {
            (None | Some("abs"), None) => Mixture::No,
            (Some(l), None) if l.starts_with('&') => Mixture::Racemate,
            (Some(l), None) if l.starts_with("or") => Mixture::Either,
            _ => Mixture::Groups,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub text: String,
    /// What the name does not say.
    pub note: Option<&'static str>,
}

/// The name of a molecule, if there is one that reads back as the same.
pub fn of(smiles: &str, mixture: Mixture) -> Option<Name> {
    let budget = Budget::default();
    let named = nazuchem::smiles_to_name(smiles).ok()?;
    let mut text = named.text;
    let mut note = (!named.omitted_stereo.is_empty())
        .then_some("Some of the stereochemistry is not in the name.");
    match nazuchem::name_to_smiles(&text) {
        Ok(_) if note.is_some() => {}
        Ok(back) => s2n::verify_identity(smiles, &back, &budget).ok()?,
        Err(_) => note = Some("This name could not be checked by reading it back."),
    }
    let same = |a: &str, b: &str| {
        matches!((s2n::canonical_smiles(a, &budget), s2n::canonical_smiles(b, &budget)),
            (Ok(a), Ok(b)) if a == b)
    };
    // A molecule that is its own mirror image is no mixture.
    if mixture != Mixture::No && !same(smiles, &mirrored(smiles)) {
        match mixture {
            Mixture::Racemate => text.insert_str(0, "rac-"),
            Mixture::Either => text.insert_str(0, "rel-"),
            _ => note = Some("The name is of what is drawn, without the groups of centers."),
        }
    }
    Some(Name { text, note })
}

/// SMILES with every tetrahedral center turned over.
fn mirrored(smiles: &str) -> String {
    let marked = smiles.replace("@@", "\0");
    marked.replace('@', "@@").replace('\0', "@")
}

/// Names that are being worked out.
pub enum Names {
    /// Indigo writes the SMILES; the number of that job.
    Asked(u64, Vec<Mixture>),
    /// Naming takes seconds for some, so neither the window nor Indigo waits.
    Started(Receiver<Vec<Option<Name>>>),
    Done(Vec<Option<Name>>),
}

impl Names {
    pub(crate) fn arrived(&mut self, job: u64, smiles: Vec<Option<String>>) {
        let Names::Asked(asked, mixtures) = self else { return };
        if *asked != job {
            return;
        }
        let all: Vec<_> = smiles.into_iter().zip(std::mem::take(mixtures)).collect();
        let (tell, names) = channel();
        // Large molecules go deep.
        let thread = std::thread::Builder::new().stack_size(16 << 20);
        let started = thread.spawn(move || {
            let named = all.into_iter().map(|(s, mixture)| of(&s?, mixture)).collect();
            // Nobody listens any more if the window was closed.
            let _ = tell.send(named);
        });
        // Without a thread the receiver finds nobody, which shows as no name.
        drop(started);
        *self = Names::Started(names);
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui) {
        if let Names::Started(names) = self {
            match names.try_recv() {
                Ok(all) => *self = Names::Done(all),
                Err(TryRecvError::Disconnected) => *self = Names::Done(vec![None]),
                Err(TryRecvError::Empty) => {}
            }
        }
        match self {
            Names::Done(all) if all.is_empty() => {}
            Names::Done(all) => {
                ui.label(if all.len() > 1 { "Names:" } else { "Name:" });
                let scroll = egui::ScrollArea::vertical().max_height(160.0);
                scroll.show(ui, |ui| {
                    for name in all {
                        let Some(name) = name else {
                            ui.colored_label(theme::GRAY, "No name was found for this.");
                            continue;
                        };
                        let mut text = name.text.clone();
                        let edit = egui::TextEdit::multiline(&mut text).desired_rows(1);
                        let edit = edit.background_color(theme::DISABLED);
                        ui.add(edit.margin(egui::vec2(7.0, 4.0)).desired_width(296.0));
                        if let Some(note) = name.note {
                            ui.colored_label(theme::GRAY, note);
                        }
                    }
                });
            }
            _ => {
                ui.label("Name:");
                ui.spinner();
            }
        }
    }
}
