//! The template libraries that come with Ketcher, and a user's own.

use std::rc::Rc;

use crate::edit::Template;
use crate::mol;

/// The rings on the bottom toolbar, in Ketcher's order.
pub const RINGS: &str = include_str!("../data/rings.sdf");
pub const STRUCTURES: &str = include_str!("../data/library.sdf");
pub const FUNCTIONAL_GROUPS: &str = include_str!("../data/fg.sdf");
pub const SALTS_AND_SOLVENTS: &str = include_str!("../data/salts-and-solvents.sdf");

/// Read templates from an SDF file. Records that cannot be read are left out.
pub fn read(sdf: &str) -> Vec<Rc<Template>> {
    let records = mol::read_sdf(sdf);
    let templates = records.iter().enumerate().filter_map(|(i, r)| {
        // Ketcher's own files have an empty line between records.
        let text = r.molfile.trim_start_matches(['\r', '\n']);
        let mut mol = mol::read(text).or_else(|_| mol::read(&r.molfile)).ok()?;
        mol.rescale();
        let number = |key: &str| r.prop(key).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let title = text.lines().next().unwrap_or_default().trim();
        let label = mol.sgroups.values().map(|g| g.name.clone()).find(|n| !n.is_empty());
        let name = match (title, label) {
            ("", Some(label)) => label,
            ("", None) => format!("User template {}", i + 1),
            (title, _) => title.to_string(),
        };
        let (atom, bond) = (number("atomid"), number("bondid"));
        Some(Rc::new(Template {
            name,
            group: r.prop("group").unwrap_or("User Templates").trim().to_string(),
            atom: Some(atom).filter(|a| mol.atoms.contains(*a)),
            bond: Some(bond).filter(|b| mol.bonds.contains(*b)),
            mol,
        }))
    });
    templates.collect()
}
