//! What is typed on an atom: an element with its charge, hydrogens that are
//! understood anyway (OH, NH2), or the name of a group (Ph, Boc).

use std::rc::Rc;

use crate::edit::Template;
use crate::elements::element;
use crate::geom::Vec2;
use crate::model::{Atom, Radical};

#[derive(Debug, Clone)]
pub enum Typed {
    Atom(Box<Atom>),
    Group(Rc<Template>),
}

/// Some groups are called the same as an element: Ac, Pr, Ts. On an atom with
/// bonds the group is meant, and without any the element.
pub fn read(text: &str, groups: &[Rc<Template>], has_bonds: bool) -> Option<Typed> {
    let text = text.trim();
    let exact = groups.iter().find(|g| g.name == text);
    let group = exact.or_else(|| groups.iter().find(|g| g.name.eq_ignore_ascii_case(text)));
    let is_element = |g: &&Rc<Template>| element(&g.name).is_some();
    if let Some(g) = exact.filter(|g| has_bonds || !is_element(g)) {
        return Some(Typed::Group(g.clone()));
    }
    if let Some(a) = with_hydrogens(text) {
        return Some(Typed::Atom(Box::new(a)));
    }
    // Copernicium is not a cyano group.
    if let Some(a) = atom(text).filter(|a| text.contains(&a.label)) {
        return Some(Typed::Atom(Box::new(a)));
    }
    match group.filter(|g| has_bonds || !is_element(g)) {
        Some(g) => Some(Typed::Group(g.clone())),
        None => atom(text).map(|a| Typed::Atom(Box::new(a))),
    }
}

/// `OH`, `NH2`, `NH3+`: an element and its hydrogens, in the right case.
fn with_hydrogens(text: &str) -> Option<Atom> {
    let (label, rest) = text.split_once('H')?;
    element(label)?;
    atom(&format!("{label}{}", rest.trim_start_matches(|c: char| c.is_ascii_digit())))
        .filter(|a| a.label == label)
}

/// An isotope, element, radical and charge: `13C`, `n+`, `Fe3+`, `C.`.
fn atom(text: &str) -> Option<Atom> {
    let letters = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let isotope = &text[..text.len() - letters.len()];
    let end = letters.find(|c: char| !c.is_ascii_alphabetic() && c != '*');
    let (label, rest) = letters.split_at(end.unwrap_or(letters.len()));
    let label = match label {
        "*" => "A".to_string(),
        _ => {
            let mut c = label.chars();
            c.next()?.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect()
        }
    };
    if element(&label).is_none() && !["A", "Q", "X", "M"].contains(&label.as_str()) {
        return None;
    }
    let radicals = [("^^", Radical::Triplet), (":", Radical::Singlet), (".", Radical::Doublet)];
    let (radical, charge) = radicals
        .into_iter()
        .find_map(|(sign, r)| Some((r, rest.strip_prefix(sign)?)))
        .unwrap_or((Radical::None, rest));
    let mut out = Atom::new(&label, Vec2::default());
    out.radical = radical;
    if !isotope.is_empty() {
        out.isotope = Some(isotope.parse().ok()?);
    }
    if !charge.is_empty() {
        let sign = if charge.ends_with('-') { -1 } else { 1 };
        let n = charge.strip_suffix(['+', '-'])?;
        out.charge = sign * if n.is_empty() { 1 } else { n.parse::<u8>().ok()?.into() };
    }
    Some(out)
}

/// What to type to get an atom as it is.
pub fn write(a: &Atom) -> String {
    let radical = match a.radical {
        Radical::None | Radical::Other(_) => "",
        Radical::Singlet => ":",
        Radical::Doublet => ".",
        Radical::Triplet => "^^",
    };
    let isotope = a.isotope.map(|i| i.to_string()).unwrap_or_default();
    let charge = match (a.charge, a.charge.abs()) {
        (0, _) => String::new(),
        (c, 1) => (if c < 0 { "-" } else { "+" }).to_string(),
        (c, n) => format!("{n}{}", if c < 0 { "-" } else { "+" }),
    };
    format!("{isotope}{}{radical}{charge}", a.label)
}
