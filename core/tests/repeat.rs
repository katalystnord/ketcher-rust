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
    e.choose(Tool::Repeat(Brackets::Round));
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
    e.choose(Tool::Repeat(Brackets::Square));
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

    for items in [vec![Item::Atom(2), Item::Atom(3)], vec![Item::Bond(1), Item::Bond(3)]] {
        let mut e = Editor::new(chain(6), Options::default());
        e.selection = items.into_iter().collect();
        e.choose(Tool::Repeat(Brackets::Square));
        assert_eq!(units(&e.doc), [(vec![2, 3], Some(Brackets::Square))]);
    }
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
    for shape in [Brackets::Round, Brackets::Square] {
        let mut s = chain(6);
        s.add_unit(&BTreeSet::from([2, 3]), shape);
        assert_eq!(units(&ket::read(&ket::write(&s)).unwrap()), units(&s));
        // The way Indigo 1.52 reads and writes them; it refuses any other.
        let v: serde_json::Value = serde_json::from_str(&ket::write(&s)).unwrap();
        let name = if shape == Brackets::Round { "parenthetic" } else { "square" };
        let one = serde_json::json!({ "type": name });
        let both = serde_json::json!({ "opening": one, "closing": one });
        assert_eq!(v["mol0"]["sgroups"][0]["brackets"], both);
        let text = mol::write(&s).unwrap();
        let n = i32::from(shape == Brackets::Round);
        assert!(text.contains(&format!("M  SBT  1   1   {n}\n")), "{text}");
        assert_eq!(units(&mol::read(&text).unwrap()), units(&s));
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
