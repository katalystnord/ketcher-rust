//! Monomers shown as the atoms they are made of.
//!
//! A monomer in a file carries an `expanded` flag, which is what Indigo's
//! `expandMonomers` sets. The atoms themselves are not written out: they come
//! from the monomer's template, which the document carries with it.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::geom::{Vec2, v2};
use crate::ket;
use crate::model::{Id, Struct};
use crate::monomers::LinkEnd;
use crate::scene::Item;

/// Where an attachment point of an expanded monomer leads.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub name: String,
    /// The atom a bond to another monomer starts from.
    pub atom: Id,
    /// The atoms that go away when the point is used.
    pub leaving: Vec<Id>,
}

/// A monomer drawn out: its atoms, its bonds, and its attachment points.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub atoms: Struct,
    pub points: Vec<Point>,
}

impl Struct {
    /// Whether this monomer is shown as atoms.
    pub fn is_expanded(&self, id: Id) -> bool {
        self.monomers.get(id).is_some_and(|m| m.value.get("expanded") == Some(&Value::Bool(true)))
    }

    /// Show a monomer as atoms, or as itself again.
    pub fn set_monomer_expanded(&mut self, id: Id, expanded: bool) {
        if let Some(m) = self.monomers.get_mut(id) {
            m.value.insert("expanded".into(), Value::Bool(expanded));
        }
    }

    /// The template a monomer is made from.
    fn template_of(&self, id: Id) -> Option<&Value> {
        let m = self.monomers.get(id)?;
        let key = format!("monomerTemplate-{}", m.template);
        let find = |k: &String| *k == key || *k == m.template;
        self.unknown.defs.iter().find(|(k, _)| find(k)).map(|(_, v)| v)
    }

    /// The atoms a monomer is made of, where they belong on the canvas, with
    /// the leaving groups of every point that is in use already taken out.
    /// Nothing comes back for a monomer whose template holds no atoms, such
    /// as an unresolved one or a choice of several.
    pub fn monomer_atoms(&self, id: Id) -> Option<Drawn> {
        let m = self.monomers.get(id)?;
        let template = self.template_of(id)?;
        if template["type"] != "monomerTemplate" {
            return None;
        }
        let (piece, places) = ket::read_molecule(template, None)?;
        if piece.atoms.is_empty() {
            return None;
        }
        let at = |i: usize| places.get(i).copied().flatten();
        let names = crate::monomers::point_names(template);
        let mut atoms = piece;
        let listed = template["attachmentPoints"].as_array().into_iter().flatten();
        let points: Vec<Point> = listed
            .zip(names)
            .filter_map(|(p, name)| {
                let leaving = p["leavingGroup"]["atoms"].as_array().into_iter().flatten();
                Some(Point {
                    name,
                    atom: at(p["attachmentAtom"].as_u64()? as usize)?,
                    leaving: leaving.filter_map(|a| at(a.as_u64()? as usize)).collect(),
                })
            })
            .collect();

        // Where it sits, with the shift Indigo gives an expanded monomer.
        let shift = m.value.get("transformation").and_then(|t| {
            let s = t.get("shift")?;
            Some(v2(s.get("x")?.as_f64()?, 0.0 - s.get("y")?.as_f64()?))
        });
        let by = m.pos + shift.unwrap_or(Vec2::default());
        for a in atoms.atoms.values_mut() {
            a.pos = a.pos + by;
        }

        // The points that lead somewhere lose their leaving groups.
        let used = self.points_in_use(id);
        let gone: Vec<Id> = points
            .iter()
            .filter(|p| used.contains(&p.name))
            .flat_map(|p| p.leaving.clone())
            .collect();
        let sel = gone.into_iter().map(Item::Atom).collect();
        atoms.delete(&sel);
        Some(Drawn { atoms, points })
    }

    /// Which attachment points of a monomer have a bond on them.
    pub fn points_in_use(&self, id: Id) -> Vec<String> {
        let ends = self.links.values().filter(|l| !l.is_hydrogen()).flat_map(|l| l.ends.clone());
        ends.filter_map(|e| match e {
            LinkEnd::Monomer(m, point) if m == id => Some(point),
            _ => None,
        })
        .collect()
    }

    /// Every monomer that is shown as atoms, with those atoms.
    pub fn expanded_monomers(&self) -> BTreeMap<Id, Drawn> {
        let ids = self.monomers.ids().filter(|id| self.is_expanded(*id));
        ids.filter_map(|id| Some((id, self.monomer_atoms(id)?))).collect()
    }
}
