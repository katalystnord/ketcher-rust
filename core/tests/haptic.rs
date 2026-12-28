//! Haptic bonds and attachment groups.

use std::collections::BTreeSet;

use ketcher_core::edit::Selection;
use ketcher_core::editor::*;
use ketcher_core::geom::v2;
use ketcher_core::haptic::{HapticEnd, NOT_HAPTIC, ONLY_HAPTIC};
use ketcher_core::model::*;
use ketcher_core::scene::Item;
use ketcher_core::topology::{Topology, ValenceMode};
use ketcher_core::{ket, mol};

const PX: f64 = 1.0 / 40.0;
const SINGLE: Tool = Tool::Bond { kind: BondKind::Single, stereo: BondStereo::None };

fn at(x: f64, y: f64) -> Pointer {
    Pointer { at: v2(x, y), ..Default::default() }
}
fn click(e: &mut Editor, x: f64, y: f64) {
    e.hover(&at(x, y));
    e.press(&at(x, y));
    e.release(&at(x, y));
}
fn drag(e: &mut Editor, from: (f64, f64), to: (f64, f64)) {
    let (from, to) = (at(from.0, from.1), at(to.0, to.1));
    e.press(&from);
    for i in 1..=5 {
        e.drag(&at_between(&from, &to, f64::from(i) / 5.0), PX);
    }
    e.release(&to);
}
fn at_between(a: &Pointer, b: &Pointer, t: f64) -> Pointer {
    Pointer { at: a.at.lerp(b.at, t), ..*a }
}

/// A chain of four carbon atoms from 0 to 3, and an iron atom above it.
fn chain_and_iron() -> (Editor, Vec<Id>, Id) {
    let mut s = Struct::default();
    let c: Vec<Id> = (0..4).map(|i| s.atoms.add(Atom::new("C", v2(f64::from(i), 0.0)))).collect();
    for w in c.windows(2) {
        s.bonds.add(Bond::new(w[0], w[1], BondKind::Single, BondStereo::None));
    }
    let fe = s.atoms.add(Atom::new("Fe", v2(1.0, -3.0)));
    let mut e = Editor::default();
    e.edit(|d| *d = s);
    (e, c, fe)
}

/// The same with the first three atoms in a group that the iron is bonded to.
fn bonded() -> (Editor, Vec<Id>, Id, Id) {
    let (mut e, c, fe) = chain_and_iron();
    let group = e.edit(|s| {
        let g = s.add_attachment_group(&c[..3].iter().copied().collect());
        s.add_haptic([HapticEnd::Atom(fe), HapticEnd::Group(g)]).expect("allowed");
        g
    });
    (e, c, fe, group)
}

fn refusals(e: &mut Editor) -> Vec<&'static str> {
    let why = |r: Request| if let Request::Refuse(why) = r { Some(why) } else { None };
    e.requests.drain(..).filter_map(why).collect()
}

#[test]
fn a_group_needs_atoms_that_hang_together() {
    let (e, c, fe) = chain_and_iron();
    let atoms = |ids: &[Id]| -> Selection { ids.iter().copied().map(Item::Atom).collect() };
    assert!(e.doc.can_group(&atoms(&c[..3])));
    assert!(!e.doc.can_group(&atoms(&c[..1])), "too few");
    assert!(!e.doc.can_group(&atoms(&[c[0], c[2]])), "a gap");
    assert!(!e.doc.can_group(&atoms(&[c[0], fe])), "not bonded");
    let mut s = e.doc.clone();
    s.add_attachment_group(&c[..2].iter().copied().collect());
    assert!(!s.can_group(&atoms(&c[1..3])), "one is in a group");
    assert!(s.can_group(&atoms(&c[2..])));
}

#[test]
fn a_bond_is_drawn_to_a_group() {
    let (mut e, c, fe) = chain_and_iron();
    let g = e.edit(|s| s.add_attachment_group(&c[..3].iter().copied().collect()));
    e.choose(Tool::Haptic);
    drag(&mut e, (1.0, -3.0), (1.1, 0.2));
    let ends: Vec<_> = e.doc.haptics.values().map(|h| h.ends).collect();
    assert_eq!(ends, [[HapticEnd::Atom(fe), HapticEnd::Group(g)]]);
    assert_eq!((e.doc.atoms.len(), refusals(&mut e).len()), (5, 0));
    e.undo();
    assert!(e.doc.haptics.is_empty());

    // From the group to nothing makes a new atom, half as far again as usual.
    e.choose(Tool::Haptic);
    drag(&mut e, (1.0, 0.0), (1.0, 2.0));
    let new = e.doc.atoms.values().last().unwrap();
    assert!(new.pos.dist(v2(1.0, 1.5)) < 1e-9, "{:?}", new.pos);
    assert_eq!(e.doc.haptics.len(), 1);
}

#[test]
fn only_a_metal_bonds_to_one_atom() {
    let (mut e, c, _) = chain_and_iron();
    e.choose(Tool::Haptic);
    // Two carbon atoms cannot, nor can a bond drawn on the bare canvas.
    drag(&mut e, (0.0, 0.0), (3.0, 0.0));
    assert_eq!(refusals(&mut e), [NOT_HAPTIC]);
    drag(&mut e, (6.0, 4.0), (8.0, 4.0));
    assert_eq!(refusals(&mut e), [NOT_HAPTIC]);
    click(&mut e, 6.0, 4.0);
    click(&mut e, 0.5, 0.0);
    assert_eq!(refusals(&mut e), [NOT_HAPTIC, NOT_HAPTIC]);
    assert_eq!((e.doc.atoms.len(), e.doc.bonds.len(), e.doc.haptics.len()), (5, 3, 0));
    assert!(!e.is_dragging());
    // Iron and carbon can.
    drag(&mut e, (1.0, -3.0), (1.0, 0.0));
    assert_eq!((e.doc.haptics.len(), e.doc.atoms.len()), (1, 5));
    // The carbon has one hydrogen less for it, and the element is held to it.
    let info = |e: &Editor| Topology::new(&e.doc, ValenceMode::default()).info(c[1]).implicit_h;
    assert_eq!(info(&e), 1);
    e.choose(Tool::Atom(Box::new(Atom::new("Ni", v2(0.0, 0.0)))));
    click(&mut e, 1.0, 0.0);
    assert_eq!(e.doc.atoms.get(c[1]).unwrap().label, "C");
    // An ordinary bond takes its place.
    e.choose(SINGLE);
    drag(&mut e, (1.0, -3.0), (1.0, 0.0));
    assert_eq!((e.doc.haptics.len(), e.doc.bonds.len()), (0, 4));
}

#[test]
fn other_bonds_are_refused_at_a_group() {
    let (mut e, ..) = bonded();
    e.choose(SINGLE);
    // The middle of the group is right on an atom here, and goes first.
    let before = e.doc.clone();
    drag(&mut e, (6.0, 2.0), (1.0, 0.0));
    assert_eq!(refusals(&mut e), [ONLY_HAPTIC]);
    assert_eq!(e.doc, before);
    click(&mut e, 1.0, -1.5);
    assert_eq!(refusals(&mut e), [ONLY_HAPTIC], "the haptic bond itself");
    assert_eq!(e.doc.haptics.len(), 1);
}

#[test]
fn deleting_asks_before_a_group_falls_apart() {
    let (mut e, c, fe, g) = bonded();
    // An atom at the end can go without a word; the group shrinks.
    e.selection = [Item::Atom(c[0])].into();
    e.delete_selection();
    assert_eq!(e.doc.attachment_groups.get(g).unwrap().atoms, [c[1], c[2]]);
    assert_eq!(e.doc.haptics.len(), 1);
    // With one atom left there is no group, and no bond to it.
    e.selection = [Item::Atom(c[1])].into();
    e.delete_selection();
    assert!(e.doc.attachment_groups.is_empty() && e.doc.haptics.is_empty());
    e.undo();
    e.undo();

    let middle = Selection::from([Item::Atom(c[1])]);
    e.selection = middle.clone();
    e.delete_selection();
    assert_eq!(e.requests.drain(..).collect::<Vec<_>>(), [Request::Split(middle.clone())]);
    assert!(e.doc.atoms.contains(c[1]), "nothing is gone yet");
    e.edit(|s| s.delete(&middle));
    assert!(e.doc.attachment_groups.is_empty() && e.doc.haptics.is_empty());
    assert!(e.doc.atoms.contains(fe));
}

#[test]
fn a_click_on_a_group_selects_it_with_its_atoms() {
    let (mut e, c, fe) = chain_and_iron();
    let g = e.edit(|s| s.add_attachment_group(&c[..2].iter().copied().collect()));
    e.edit(|s| s.add_haptic([HapticEnd::Group(g), HapticEnd::Atom(fe)]));
    e.choose(Tool::Select(SelectMode::Rectangle));
    click(&mut e, 0.5, 0.0);
    assert_eq!(e.selection.len(), 4, "{:?}", e.selection);
    assert_eq!(e.doc.group_of_selection(&e.selection), Some(g));
    // The whole structure goes over the haptic bond.
    e.selection.clear();
    e.choose(Tool::Select(SelectMode::Structure));
    click(&mut e, 3.0, 0.0);
    assert_eq!(e.selection, e.doc.select_all());
}

#[test]
fn copies_bring_what_is_selected() {
    let (e, c, fe, g) = bonded();
    let all = e.doc.copy(&e.doc.select_all());
    assert_eq!((all.attachment_groups.len(), all.haptics.len()), (1, 1));
    let atoms: BTreeSet<Id> = c.iter().copied().chain([fe]).collect();
    let only: Selection = atoms.into_iter().map(Item::Atom).collect();
    let bare = e.doc.copy(&only);
    assert_eq!((bare.attachment_groups.len(), bare.haptics.len()), (0, 0));
    let group = e.doc.copy(&e.doc.select_group(g));
    assert_eq!((group.atoms.len(), group.attachment_groups.len()), (3, 1));
    // The bond brings the atoms at both of its ends.
    let bond = e.doc.haptics.ids().next().unwrap();
    let bond = e.doc.copy(&[Item::Haptic(bond)].into());
    assert_eq!((bond.atoms.len(), bond.haptics.len()), (4, 1));

    let mut twice = e.doc.clone();
    let new = twice.paste(&all);
    assert_eq!((twice.haptics.len(), twice.attachment_groups.len()), (2, 2));
    assert_eq!(new.len(), 5 + 3 + 1 + 1);
}

#[test]
fn files_keep_groups_with_and_without_a_bond() {
    let (e, c, ..) = bonded();
    let mut s = e.doc.clone();
    let far = s.atoms.add(Atom::new("C", v2(9.0, 0.0)));
    let near = s.atoms.add(Atom::new("C", v2(8.0, 0.0)));
    s.bonds.add(Bond::new(near, far, BondKind::Double, BondStereo::None));
    s.add_attachment_group(&[near, far].into());
    // Between two atoms the metal is written first.
    let fe = s.atoms.add(Atom::new("Fe", v2(3.0, -3.0)));
    s.add_haptic([HapticEnd::Atom(c[3]), HapticEnd::Atom(fe)]).unwrap();
    let text = ket::write(&s);
    let again = ket::read(&text).unwrap();
    assert_eq!((again.attachment_groups.len(), again.haptics.len()), (2, 2));
    assert_eq!(ket::write(&again), text);
    for h in again.haptics.values() {
        let first = h.atoms().next().unwrap();
        assert_eq!(again.atoms.get(first).unwrap().label, "Fe");
    }

    // A molfile gets an atom in the middle of a group, and bonds of type 11.
    let text = mol::write(&e.doc).unwrap();
    assert!(text.contains(" *   0") && text.contains("  5  6 11"), "{text}");
}

#[test]
fn merging_keeps_a_group_and_its_bond() {
    let (e, c, fe, g) = bonded();
    let mut s = e.doc.clone();
    let new = s.atoms.add(Atom::new("N", v2(2.0, 0.1)));
    s.merge_atoms(new, c[2]);
    assert_eq!(s.attachment_groups.get(g).unwrap().atoms, c[..3]);
    let other = s.atoms.add(Atom::new("Ru", v2(1.0, -3.1)));
    s.merge_atoms(other, fe);
    assert_eq!(s.haptics.len(), 1);
    assert_eq!(s.atoms.get(fe).unwrap().label, "Ru");
}
