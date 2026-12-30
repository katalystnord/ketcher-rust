//! Repeating units with brackets on the bonds they cut.

use std::collections::BTreeSet;

use ketcher_core::editor::*;
use ketcher_core::geom::{Vec2, v2};
use ketcher_core::model::*;
use ketcher_core::repeat::{NO_UNIT, OVERLAP};
use ketcher_core::scene::{Item, Options};
use ketcher_core::{ket, mol};

/// A zigzag of carbons with these bonds between them.
fn chain(n: u32) -> Struct {
    let mut s = Struct::default();
    for i in 0..n {
        s.atoms.add(Atom::new("C", v2(f64::from(i) * 0.866, f64::from(i % 2) * 0.5)));
        if i > 0 {
            s.bonds.add(Bond::new(i - 1, i, BondKind::Single, BondStereo::None));
        }
    }
    s
}
fn editor(s: Struct) -> Editor {
    let mut e = Editor::new(s, Options::default());
    e.choose(Tool::SGroup(Brackets::Round));
    e
}
fn middle(e: &Editor, bond: Id) -> Vec2 {
    let b = e.doc.bonds.get(bond).unwrap();
    e.doc.pos(b.begin).lerp(e.doc.pos(b.end), 0.5)
}
fn click(e: &mut Editor, at: Vec2) {
    let p = Pointer { at, ..Default::default() };
    e.hover(&p);
    e.press(&p);
    e.release(&p);
}
fn click_bonds(e: &mut Editor, bonds: [Id; 2]) {
    for b in bonds {
        click(e, middle(e, b));
    }
}
fn units(s: &Struct) -> Vec<(Vec<Id>, Option<Brackets>)> {
    s.sgroups.values().map(|g| (g.atoms.clone(), g.brackets)).collect()
}

#[test]
fn two_clicks_make_a_unit() {
    let mut e = editor(chain(6));
    let [first, second] = [1, 3].map(|b| middle(&e, b));
    click(&mut e, first);
    assert_eq!(e.selection, BTreeSet::from([Item::Bond(1)]));
    assert!(!e.can_undo());
    click(&mut e, second);
    assert_eq!(units(&e.doc), [(vec![2, 3], Some(Brackets::Round))]);
    let g = e.doc.sgroups.values().next().unwrap();
    assert_eq!((g.kind.as_str(), &*g.subscript, &*g.connectivity), ("SRU", "n", "ht"));
    assert!(e.selection.is_empty() && e.requests.is_empty());

    // Both stand upright on the middle of their bonds.
    let [a, b] = e.doc.brackets_of(g).unwrap();
    assert!(a.at.dist(middle(&e, 1)) < 1e-9 && b.at.dist(middle(&e, 3)) < 1e-9);
    assert!(a.out.dist(v2(-1.0, 0.0)) < 1e-9 && b.out.dist(v2(1.0, 0.0)) < 1e-9);

    // The other shape, by clicking a bracket.
    e.choose(Tool::SGroup(Brackets::Square));
    let end = b.ends()[0];
    click(&mut e, end.lerp(b.at, 0.3));
    assert_eq!(units(&e.doc), [(vec![2, 3], Some(Brackets::Square))]);
    // The same bonds again do not make a second one.
    click_bonds(&mut e, [3, 1]);
    assert_eq!(e.doc.sgroups.len(), 1);
    e.undo();
    e.undo();
    assert!(e.doc.sgroups.is_empty());
}

#[test]
fn a_drag_or_a_selection_does_too() {
    let mut e = editor(chain(6));
    let [from, to] = [0, 4].map(|b| Pointer { at: middle(&e, b), ..Default::default() });
    e.press(&from);
    e.drag(&to, 1.0 / 40.0);
    e.release(&to);
    assert_eq!(units(&e.doc)[0].0, [1, 2, 3, 4]);

    let mut e = Editor::new(chain(6), Options::default());
    e.selection = [Item::Bond(1), Item::Bond(3)].into();
    e.choose(Tool::SGroup(Brackets::Square));
    assert_eq!(units(&e.doc), [(vec![2, 3], Some(Brackets::Square))]);
}

#[test]
fn some_bonds_enclose_nothing() {
    let mut two = chain(3);
    let other = two.merge(&chain(3));
    assert_eq!(other.len(), 3);
    let mut e = editor(two);
    e.requests.clear();
    // Of two molecules, which lie on each other: straight to the question.
    assert_eq!(e.doc.unit_between(0, 2), None);
    assert_eq!(e.doc.unit_between(1, 1), None);

    // One bond of a ring and one outside.
    let mut ring = chain(5);
    ring.bonds.add(Bond::new(0, 2, BondKind::Single, BondStereo::None));
    e = editor(ring);
    click_bonds(&mut e, [0, 3]);
    assert_eq!(e.requests.pop(), Some(Request::Refuse(NO_UNIT)));
    // Two bonds of a ring: the smaller part.
    assert_eq!(e.doc.unit_between(0, 1), Some(BTreeSet::from([1])));

    // Units may be inside each other but not overlap in part.
    e = editor(chain(8));
    click_bonds(&mut e, [1, 4]);
    click_bonds(&mut e, [2, 3]);
    assert_eq!(e.doc.sgroups.len(), 2);
    click_bonds(&mut e, [2, 6]);
    assert_eq!(e.requests.pop(), Some(Request::Refuse(OVERLAP)));
    assert_eq!(e.doc.sgroups.len(), 2);
}

#[test]
fn brackets_lie_across_a_chain_that_goes_down() {
    let mut s = chain(6);
    for a in s.atoms.values_mut() {
        a.pos = v2(a.pos.y, a.pos.x);
    }
    let mut e = editor(s);
    click_bonds(&mut e, [1, 3]);
    let g = e.doc.sgroups.values().next().unwrap();
    let [a, b] = e.doc.brackets_of(g).unwrap();
    assert!(a.out.dist(v2(0.0, -1.0)) < 1e-9 && b.out.dist(v2(0.0, 1.0)) < 1e-9);
    // The n is under the right end of the lower one.
    let [right, left] = b.ends();
    assert!(right.x > left.x);
}

#[test]
fn the_shape_is_kept_in_files() {
    for shape in Brackets::ALL {
        let mut s = chain(6);
        s.add_unit(&BTreeSet::from([2, 3]), shape);
        assert_eq!(units(&ket::read(&ket::write(&s)).unwrap()), units(&s));
        // The way Indigo 1.52 reads and writes them; it refuses any other.
        let v: serde_json::Value = serde_json::from_str(&ket::write(&s)).unwrap();
        let one = serde_json::json!({ "type": shape.name() });
        let both = serde_json::json!({ "opening": one, "closing": one });
        assert_eq!(v["mol0"]["sgroups"][0]["brackets"], both);
        let text = mol::write(&s).unwrap();
        let n = i32::from(shape == Brackets::Round);
        assert!(text.contains(&format!("M  SBT  1   1   {n}\n")), "{text}");
        // Molfiles only know round ones and square ones.
        let kept = if shape == Brackets::Curly { Brackets::Square } else { shape };
        assert_eq!(units(&mol::read(&text).unwrap()), [(vec![2, 3], Some(kept))]);
    }
    // Without one, files are as Ketcher writes them.
    let mut s = chain(6);
    s.sgroups.add(SGroup::new(SGroupKind::Sru, vec![2, 3]));
    assert!(!mol::write(&s).unwrap().contains("SBT"));
    assert!(!ket::write(&s).contains("brackets"));
}

#[test]
fn an_end_cut_off_leaves_a_box() {
    let mut s = chain(6);
    s.add_unit(&BTreeSet::from([2, 3]), Brackets::Round);
    s.delete(&BTreeSet::from([Item::Atom(4)]));
    let g = s.sgroups.values().next().unwrap();
    let [a, b] = s.brackets_of(g).unwrap();
    assert!(a.at.x < s.pos(2).x && b.at.x > s.pos(3).x && a.at.y == b.at.y);
}

#[test]
fn a_bracket_can_be_dragged_to_another_bond() {
    let mut e = editor(chain(9));
    click_bonds(&mut e, [1, 3]);
    let drag = |e: &mut Editor, from: Vec2, to: Vec2| {
        let [from, to] = [from, to].map(|at| Pointer { at, ..Default::default() });
        e.press(&from);
        e.drag(&to, 1.0 / 40.0);
        e.release(&to);
    };
    let grip = |e: &Editor, bond: Id| middle(e, bond) + v2(0.0, 0.4);
    let (from, to) = (grip(&e, 3), middle(&e, 5));
    drag(&mut e, from, to);
    assert_eq!(units(&e.doc), [(vec![2, 3, 4, 5], Some(Brackets::Round))]);
    e.undo();
    assert_eq!(units(&e.doc)[0].0, [2, 3]);
    e.redo();
    // Past the other bracket.
    let (from, to) = (grip(&e, 1), middle(&e, 7));
    drag(&mut e, from, to);
    assert_eq!(units(&e.doc)[0].0, [6, 7]);
    assert!(e.requests.is_empty());
    // Not halfway into another unit.
    click_bonds(&mut e, [1, 3]);
    let (from, to) = (grip(&e, 5), grip(&e, 2) + v2(0.1, 0.0));
    drag(&mut e, from, to);
    assert!(e.requests.is_empty());
    assert_eq!(units(&e.doc)[0].0, [4, 5, 6, 7]);
}

#[test]
fn a_bracket_goes_along_with_the_pointer() {
    for tool in [Tool::SGroup(Brackets::Square), Tool::Select(SelectMode::Rectangle)] {
        let mut e = editor(chain(9));
        click_bonds(&mut e, [1, 3]);
        let before = e.doc.clone();
        e.choose(tool);
        let at = |at: Vec2| Pointer { at, ..Default::default() };
        // From its very middle, where the bond is as well.
        let from = middle(&e, 3);
        e.hover(&at(from));
        assert!(e.is_on_bracket());
        e.press(&at(from));
        // It is seen on its way, and can be let go anywhere.
        e.drag(&at(middle(&e, 4)), 1.0 / 40.0);
        assert_eq!(units(&e.doc)[0].0, [2, 3, 4]);
        let to = at(middle(&e, 5) + v2(0.2, 2.0));
        e.drag(&to, 1.0 / 40.0);
        e.release(&to);
        assert_eq!(units(&e.doc), [(vec![2, 3, 4, 5], Some(Brackets::Round))]);
        assert!(e.doc.atoms.iter().all(|(id, a)| a.pos == before.pos(id)));
        e.undo();
        assert_eq!(e.doc, before);

        // Escape puts it back.
        e.press(&at(from));
        e.drag(&to, 1.0 / 40.0);
        e.cancel();
        assert_eq!(e.doc, before);
    }
}

#[test]
fn the_next_unit_can_start_where_one_ends() {
    let mut e = editor(chain(9));
    click_bonds(&mut e, [1, 3]);
    click_bonds(&mut e, [3, 5]);
    let round = Some(Brackets::Round);
    assert_eq!(units(&e.doc), [(vec![2, 3], round), (vec![4, 5], round)]);
}

#[test]
fn a_click_on_the_n_asks_for_another() {
    let mut e = editor(chain(6));
    click_bonds(&mut e, [1, 3]);
    e.choose(Tool::Select(SelectMode::Rectangle));
    let text = |m: &&ketcher_core::scene::Mark| {
        matches!(m.form, ketcher_core::scene::Form::Text { .. })
            && matches!(m.item, Item::SGroup(_))
    };
    let r = e.scene.marks.iter().find(text).and_then(|m| m.form.bounds()).unwrap();
    let at = r.center() * (1.0 / e.options.scale);
    click(&mut e, at);
    assert!(matches!(e.requests.pop(), Some(Request::SGroup { id: Some(_), .. })));
    assert!(e.requests.is_empty());
    // It is small, so near it will do, and with the tool that drew it too.
    click(&mut e, at + v2(0.3, 0.1));
    assert!(matches!(e.requests.pop(), Some(Request::SGroup { id: Some(_), .. })));
    e.selection.clear();
    e.choose(Tool::SGroup(Brackets::Round));
    click(&mut e, at + v2(0.2, 0.1));
    assert!(matches!(e.requests.pop(), Some(Request::SGroup { id: Some(_), .. })));
    e.choose(Tool::Select(SelectMode::Rectangle));
    // On a bracket itself a click only selects.
    let on_bracket = middle(&e, 3) + v2(0.0, 0.4);
    click(&mut e, on_bracket);
    assert!(e.requests.is_empty() && !e.selection.is_empty());
}

#[test]
fn all_other_groups_are_asked_about() {
    let is_for = |r: Option<Request>, id: Option<Id>, atoms: &[Id]| {
        let atoms: BTreeSet<Id> = atoms.iter().copied().collect();
        matches!(r, Some(Request::SGroup { id: i, atoms: a, .. }) if i == id && a == atoms)
    };
    // Selected atoms, also when brackets could go around them.
    let mut e = Editor::new(chain(6), Options::default());
    e.selection = [Item::Atom(2), Item::Atom(3)].into();
    e.choose(Tool::SGroup(Brackets::Round));
    assert!(is_for(e.requests.pop(), None, &[2, 3]) && e.doc.sgroups.is_empty());

    // An atom right away, a bond with the second click.
    let mut e = editor(chain(6));
    let at = e.doc.pos(3);
    click(&mut e, at);
    assert!(is_for(e.requests.pop(), None, &[3]));
    let at = middle(&e, 2);
    click(&mut e, at);
    assert!(e.requests.is_empty());
    // One bond that waits for another is not a selection.
    assert!(!e.has_selection_for_group());
    click(&mut e, at);
    assert!(is_for(e.requests.pop(), None, &[2, 3]) && e.selection.is_empty());

    // Brackets that have the shape already.
    click_bonds(&mut e, [1, 3]);
    let on_bracket = middle(&e, 3) + v2(0.0, -0.5);
    click(&mut e, on_bracket);
    assert!(is_for(e.requests.pop(), Some(0), &[2, 3]));
    // Where they cross the bond it takes two clicks.
    let at = middle(&e, 3);
    click(&mut e, at);
    click(&mut e, at);
    assert!(is_for(e.requests.pop(), Some(0), &[2, 3]) && e.requests.is_empty());
}

fn charge(s: &mut Struct, atom: Id, charge: i32) {
    s.atoms.get_mut(atom).unwrap().charge = charge;
}
fn ion(label: &str, charge: i32, at: Vec2) -> Atom {
    Atom { charge, ..Atom::new(label, at) }
}
/// Eight carbons with charges on the fourth and the seventh.
fn salt() -> Struct {
    let mut s = chain(8);
    charge(&mut s, 3, -1);
    charge(&mut s, 6, -1);
    s
}
fn near(s: &Struct, atom: Id) -> Vec2 {
    s.pos(atom) + v2(0.0, 0.7)
}

#[test]
fn an_ion_beside_a_unit_is_a_part_of_it() {
    // Before the brackets.
    let mut s = salt();
    let at = near(&s, 3);
    let sodium = s.atoms.add(ion("Na", 1, at));
    let mut e = editor(s);
    click_bonds(&mut e, [1, 3]);
    assert_eq!(units(&e.doc), [(vec![2, 3, sodium], Some(Brackets::Round))]);
    // It is not in the way of the brackets, nor of another shape for them.
    let g = e.doc.sgroups.values().next().unwrap();
    assert!(e.doc.brackets_of(g).unwrap()[0].at.dist(middle(&e, 1)) < 1e-9);
    e.choose(Tool::SGroup(Brackets::Curly));
    click_bonds(&mut e, [1, 3]);
    assert_eq!(units(&e.doc), [(vec![2, 3, sodium], Some(Brackets::Curly))]);
    e.undo();
    e.undo();
    assert!(e.doc.sgroups.is_empty() && e.doc.atoms.contains(sodium));

    // After them, all of it one step to undo.
    let mut e = editor(salt());
    click_bonds(&mut e, [1, 3]);
    let at = near(&e.doc, 3);
    let sodium = e.edit(|s| s.atoms.add(ion("Na", 1, at)));
    assert_eq!(units(&e.doc)[0].0, [2, 3, sodium]);
    e.undo();
    assert_eq!(units(&e.doc)[0].0, [2, 3]);
    e.redo();
    assert_eq!(units(&e.doc)[0].0, [2, 3, sodium]);

    // Drawn as an atom, and only then charged.
    let mut e = editor(salt());
    click_bonds(&mut e, [1, 3]);
    let sodium = e.edit(|s| s.atoms.add(ion("Na", 0, at)));
    assert_eq!(units(&e.doc)[0].0, [2, 3]);
    e.edit(|s| charge(s, sodium, 1));
    assert_eq!(units(&e.doc)[0].0, [2, 3, sodium]);
}

#[test]
fn other_ions_stay_out_of_a_unit() {
    let mut e = editor(salt());
    click_bonds(&mut e, [1, 3]);
    let (by, by_other) = (near(&e.doc, 3), near(&e.doc, 6));
    let far = e.doc.pos(3) + v2(0.0, 1.6);
    // Of the same charge, too far away, beside a charge out of the unit, and none.
    for atom in [ion("Cl", -1, by), ion("Na", 1, far), ion("Na", 1, by_other), ion("Na", 0, by)] {
        e.edit(|s| s.atoms.add(atom));
        assert_eq!(units(&e.doc)[0].0, [2, 3]);
        e.undo();
    }
    // The nearest charge is the one that counts.
    let between = by_other.lerp(e.doc.pos(3), 0.3);
    e.edit(|s| s.atoms.add(ion("Na", 1, between)));
    assert_eq!(units(&e.doc)[0].0, [2, 3]);
}

#[test]
fn ions_of_several_atoms_and_units_in_units() {
    let mut s = salt();
    charge(&mut s, 3, 1);
    let mut e = editor(s);
    click_bonds(&mut e, [1, 3]);
    click_bonds(&mut e, [0, 4]);
    // Methoxide.
    let at = near(&e.doc, 3);
    let [o, c] = e.edit(|s| {
        let o = s.atoms.add(ion("O", -1, at));
        let c = s.atoms.add(Atom::new("C", at + v2(0.0, 1.0)));
        s.bonds.add(Bond::new(o, c, BondKind::Single, BondStereo::None));
        [o, c]
    });
    let atoms: Vec<Vec<Id>> = units(&e.doc).into_iter().map(|u| u.0).collect();
    assert_eq!(atoms, [vec![2, 3, o, c], vec![1, 2, 3, 4, o, c]]);
}

#[test]
fn a_dragged_bracket_keeps_the_ions_of_its_unit() {
    let mut s = salt();
    let at = near(&s, 3);
    let sodium = s.atoms.add(ion("Na", 1, at));
    // One that was put in the brackets by hand, far from any charge.
    let lithium = s.atoms.add(ion("Li", 1, v2(2.0, 6.0)));
    s.add_unit(&[2, 3, sodium, lithium].into(), Brackets::Round);
    let group = s.sgroups.ids().next().unwrap();
    let mut longer = s.clone();
    longer.move_bracket(group, 3, 4).unwrap();
    assert_eq!(units(&longer)[0].0, [2, 3, 4, sodium, lithium]);
    // The sodium goes with its charge, which is outside now.
    s.move_bracket(group, 3, 2).unwrap();
    assert_eq!(units(&s)[0].0, [2, lithium]);
}
