//! Curved arrows that go along with atoms and bonds, and moving by keys.

use ketcher_core::arrange::Arrange;
use ketcher_core::edit::Selection;
use ketcher_core::editor::*;
use ketcher_core::geom::{Vec2, v2};
use ketcher_core::label;
use ketcher_core::model::*;
use ketcher_core::scene::{Item, Options};

const ARC: ArrowMode = ArrowMode::ArcFilledTriangle;

/// Two molecules of two atoms, with an arrow from the bond of one to an atom
/// of the other.
fn attack() -> Struct {
    let mut s = Struct::default();
    for (i, x) in [0.0, 1.0, 4.0, 5.0].into_iter().enumerate() {
        s.atoms.add(Atom::new("C", v2(x, 0.0)));
        if i % 2 == 1 {
            let i = i as u32;
            s.bonds.add(Bond::new(i - 1, i, BondKind::Single, BondStereo::None));
        }
    }
    s.arrows.add(Arrow { mode: ARC, pos: [v2(0.5, 0.0), v2(4.0, -0.3)], height: Some(1.0) });
    s
}
fn ends(s: &Struct) -> [Vec2; 2] {
    s.arrows.values().next().unwrap().pos
}
fn are(s: &Struct, wanted: [Vec2; 2]) {
    let is = ends(s);
    assert!(is.iter().zip(wanted).all(|(a, b)| a.dist(b) < 1e-9), "{is:?} is not {wanted:?}");
}
fn atoms(ids: &[Id]) -> Selection {
    ids.iter().copied().map(Item::Atom).collect()
}
fn pointer(at: Vec2) -> Pointer {
    Pointer { at, ..Pointer::default() }
}

#[test]
fn ends_go_along_with_what_they_are_at() {
    let mut s = attack();
    s.move_by(&atoms(&[0, 1]), v2(0.0, 2.0));
    are(&s, [v2(0.5, 2.0), v2(4.0, -0.3)]);
    s.move_by(&atoms(&[2]), v2(1.0, 0.0));
    are(&s, [v2(0.5, 2.0), v2(5.0, -0.3)]);
    // One atom of a bond takes the middle of it half as far.
    s.move_by(&atoms(&[1]), v2(1.0, 0.0));
    are(&s, [v2(1.0, 2.0), v2(5.0, -0.3)]);
    // A molecule and the arrow: the other end stays at its atom.
    s.move_by(&[Item::Atom(0), Item::Atom(1), Item::Arrow(0)].into(), v2(0.0, 1.0));
    are(&s, [v2(1.0, 3.0), v2(5.0, -0.3)]);
    // Everything, or only the arrow: as ever.
    s.move_by(&s.clone().select_all(), v2(1.0, 0.0));
    are(&s, [v2(2.0, 3.0), v2(6.0, -0.3)]);
    s.move_by(&[Item::Arrow(0)].into(), v2(0.0, 5.0));
    are(&s, [v2(2.0, 8.0), v2(6.0, 4.7)]);
}

#[test]
fn straight_arrows_stay() {
    let mut s = attack();
    s.arrows.get_mut(0).unwrap().mode = ArrowMode::OpenAngle;
    s.move_by(&atoms(&[0, 1, 2, 3]), v2(0.0, 2.0));
    are(&s, [v2(0.5, 0.0), v2(4.0, -0.3)]);
}

#[test]
fn a_mirror_bends_them_the_other_way() {
    let mut s = attack();
    s.flip(&atoms(&[0, 1, 2, 3]), v2(2.5, 0.0), true);
    are(&s, [v2(0.5, 0.0), v2(4.0, 0.3)]);
    assert_eq!(s.arrows.get(0).unwrap().height, Some(-1.0));
    // With the arrow selected it is turned over once, not twice.
    s.flip(&s.clone().select_all(), v2(2.5, 0.0), true);
    assert_eq!(s.arrows.get(0).unwrap().height, Some(1.0));
}

#[test]
fn they_are_found_again_after_layout() {
    let before = attack();
    let mut after = before.without_held();
    assert!(after.arrows.is_empty());
    for a in after.atoms.values_mut() {
        a.pos = a.pos + v2(3.0, 1.0);
    }
    after.put_held_back(&before);
    are(&after, [v2(3.5, 1.0), v2(7.0, 0.7)]);
    assert_eq!(
        after.arrows.values().next(),
        Some(&Arrow { pos: [v2(3.5, 1.0), v2(7.0, 0.7)], ..before.arrows.get(0).unwrap().clone() })
    );
}

#[test]
fn they_are_found_again_when_molecules_come_in_another_order() {
    let mut before = attack();
    before.atoms.get_mut(0).unwrap().label = "N".into();
    // One end is free.
    let free =
        Arrow { pos: [v2(9.0, 3.0), v2(4.0, -0.3)], ..before.arrows.get(0).unwrap().clone() };
    before.arrows.add(free);
    let mut after = Struct::default();
    for part in before.components().into_iter().rev() {
        let mut one = before.without_held();
        one.atoms.retain(|a, _| part.contains(&a));
        one.bonds.retain(|_, b| part.contains(&b.begin));
        one.translate(v2(3.0, 1.0));
        after.merge(&one);
    }
    after.put_held_back(&before);
    let arrows: Vec<[Vec2; 2]> = after.arrows.values().map(|a| a.pos).collect();
    let wanted = [[v2(3.5, 1.0), v2(7.0, 0.7)], [v2(12.0, 4.0), v2(7.0, 0.7)]];
    for (a, b) in arrows.iter().flatten().zip(wanted.iter().flatten()) {
        assert!(a.dist(*b) < 1e-9, "{arrows:?}");
    }
}

#[test]
fn a_drawn_arrow_starts_on_the_middle_of_a_bond() {
    let mut s = attack();
    s.arrows = Pool::default();
    let mut e = Editor::new(s, Options::default());
    e.choose(Tool::Arrow(ARC));
    e.hover(&pointer(v2(0.6, 0.2)));
    assert_eq!(e.hover, Some(Item::Bond(0)));
    e.press(&pointer(v2(0.6, 0.2)));
    e.drag(&pointer(v2(4.1, -0.3)), 0.025);
    assert_eq!(e.hover, Some(Item::Atom(2)));
    e.release(&pointer(v2(4.1, -0.3)));
    are(&e.doc, [v2(0.5, 0.0), v2(4.1, -0.3)]);
    // An end is dragged to something else.
    e.choose(Tool::Select(SelectMode::Rectangle));
    e.press(&pointer(v2(4.1, -0.3)));
    if e.is_dragging() {
        unreachable!("nothing has moved yet");
    }
    e.cancel();
    e.selection = [Item::Arrow(0)].into();
    e.choose(Tool::Arrow(ARC));
    e.press(&pointer(v2(4.1, -0.3)));
    e.drag(&pointer(v2(4.6, 0.1)), 0.025);
    e.release(&pointer(v2(4.6, 0.1)));
    are(&e.doc, [v2(0.5, 0.0), v2(4.5, 0.0)]);
}

#[test]
fn keys_go_from_atom_to_atom() {
    let mut s = Struct::default();
    for (x, y) in [(0.0, 0.0), (0.866, 0.5), (1.732, 0.0), (0.866, 1.5)] {
        s.atoms.add(Atom::new("C", v2(x, y)));
    }
    for (a, b) in [(0, 1), (1, 2), (1, 3)] {
        s.bonds.add(Bond::new(a, b, BondKind::Single, BondStereo::None));
    }
    let mut e = Editor::new(s, Options::default());
    let [left, right, up, down] = [v2(-1.0, 0.0), v2(1.0, 0.0), v2(0.0, -1.0), v2(0.0, 1.0)];
    assert!(!e.step(right), "from nowhere");
    let at = pointer(v2(0.0, 0.0));
    e.hover(&at);
    for (way, atom) in [(right, 1), (down, 3), (up, 1), (right, 2), (left, 1), (left, 0)] {
        assert!(e.step(way));
        // The pointer still rests where it was.
        e.hover(&at);
        assert_eq!(e.hover, Some(Item::Atom(atom)));
    }
    assert!(!e.step(left));
    // A key works on the atom gone to, which stays the one.
    e.step(right);
    e.use_on_hover(&Tool::Atom(Box::new(Atom::new("N", Vec2::default()))));
    assert_eq!(e.doc.atoms.get(1).unwrap().label, "N");
    e.hover(&at);
    assert_eq!(e.hover, Some(Item::Atom(1)));
    e.hover(&pointer(v2(0.05, 0.0)));
    assert_eq!(e.hover, Some(Item::Atom(0)));
}

#[test]
fn the_last_label_is_repeated() {
    let mut e = Editor::new(attack(), Options::default());
    e.hover(&pointer(v2(0.0, 0.0)));
    assert!(!e.repeat_label());
    e.set_typed(Item::Atom(0), label::read("NH3+", &[], true).unwrap());
    e.hover(&pointer(v2(5.0, 0.0)));
    assert!(e.repeat_label());
    let labels: Vec<(&str, i32)> =
        e.doc.atoms.values().map(|a| (a.label.as_str(), a.charge)).collect();
    assert_eq!(labels, [("N", 1), ("C", 0), ("C", 0), ("N", 1)]);
}

#[test]
fn a_label_from_a_key_or_a_tool_is_repeated_too() {
    let tool = |l: &str| Tool::Atom(Box::new(Atom::new(l, Vec2::default())));
    let labels =
        |e: &Editor| -> String { e.doc.atoms.values().map(|a| a.label.as_str()).collect() };
    let mut e = Editor::new(attack(), Options::default());
    let places: Vec<Vec2> = e.doc.atoms.values().map(|a| a.pos).collect();

    e.hover(&pointer(places[0]));
    e.use_on_hover(&tool("N"));
    e.hover(&pointer(places[1]));
    assert!(e.repeat_label());
    assert_eq!(&labels(&e)[..2], "NN");

    e.choose(tool("S"));
    e.press(&pointer(places[2]));
    e.release(&pointer(places[2]));
    e.hover(&pointer(places[3]));
    assert!(e.repeat_label());
    assert_eq!(labels(&e), "NNSS");
}

#[test]
fn a_label_from_a_tool_leaves_the_charge() {
    let mut s = attack();
    s.atoms.get_mut(1).unwrap().charge = 1;
    let mut e = Editor::new(s, Options::default());
    e.hover(&pointer(v2(0.0, 0.0)));
    e.use_on_hover(&Tool::Atom(Box::new(Atom::new("N", Vec2::default()))));
    e.hover(&pointer(v2(1.0, 0.0)));
    assert!(e.repeat_label());
    let a = e.doc.atoms.get(1).unwrap();
    assert_eq!((a.label.as_str(), a.charge), ("N", 1));
}

#[test]
fn hydrogens_hold_arrows_through_layout() {
    let mut s = Struct::default();
    for (label, x) in [("O", 0.0), ("H", 3.0), ("Br", 4.0)] {
        s.atoms.add(Atom::new(label, v2(x, 0.0)));
    }
    s.bonds.add(Bond::new(1, 2, BondKind::Single, BondStereo::None));
    let arc = |a, b| Arrow { mode: ARC, pos: [a, b], height: Some(1.0) };
    s.arrows.add(arc(v2(0.0, -0.3), v2(3.0, -0.3)));
    s.arrows.add(arc(v2(3.5, 0.0), v2(4.0, -0.3)));
    let mut after = s.without_held();
    for (i, p) in [v2(10.0, 5.0), v2(12.0, 9.0), v2(12.0, 10.0)].into_iter().enumerate() {
        after.atoms.get_mut(i as u32).unwrap().pos = p;
    }
    after.put_held_back(&s);
    let ends: Vec<[Vec2; 2]> = after.arrows.values().map(|a| a.pos).collect();
    let wanted = [[v2(10.0, 4.7), v2(12.0, 8.7)], [v2(12.0, 9.5), v2(12.0, 9.7)]];
    let same = ends.iter().flatten().zip(wanted.iter().flatten()).all(|(a, b)| a.dist(*b) < 1e-9);
    assert!(same, "{ends:?}");
}

#[test]
fn an_arrow_can_go_from_a_bond_to_its_own_atom() {
    let mut s = attack();
    s.arrows = Pool::default();
    let mut e = Editor::new(s, Options::default());
    e.choose(Tool::Arrow(ARC));
    e.hover(&pointer(v2(0.5, 0.05)));
    e.press(&pointer(v2(0.5, 0.05)));
    e.drag(&pointer(v2(0.85, 0.0)), 0.025);
    e.release(&pointer(v2(0.85, 0.0)));
    are(&e.doc, [v2(0.5, 0.0), v2(1.0, 0.0)]);
}

#[test]
fn arranged_molecules_do_not_take_arrows_of_others() {
    let mut s = Struct::default();
    for x in [0.0, 1.5, 2.4, 2.8, 9.0] {
        let a = s.atoms.add(Atom::new("C", v2(x, 0.0)));
        let b = s.atoms.add(Atom::new("O", v2(x, 1.0)));
        s.bonds.add(Bond::new(a, b, BondKind::Single, BondStereo::None));
    }
    s.arrows.add(Arrow { mode: ARC, pos: [v2(1.6, -0.3), v2(20.0, 0.0)], height: Some(1.0) });
    s.arrange(&s.select_all(), Arrange::Across);
    are(&s, [v2(s.pos(2).x + 0.1, -0.3), v2(20.0, 0.0)]);
}
