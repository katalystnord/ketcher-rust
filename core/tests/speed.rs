//! Typed labels, and putting molecules in line.

use ketcher_core::arrange::Arrange;
use ketcher_core::edit::Selection;
use ketcher_core::geom::v2;
use ketcher_core::label::{Typed, read, write};
use ketcher_core::library;
use ketcher_core::model::*;
use ketcher_core::scene::Item;

fn typed(text: &str, has_bonds: bool) -> String {
    match read(text, &library::read(library::FUNCTIONAL_GROUPS), has_bonds) {
        Some(Typed::Atom(a)) => write(&a),
        Some(Typed::Group(g)) => format!("group {}", g.name),
        None => "nothing".into(),
    }
}

#[test]
fn elements_hydrogens_and_groups_are_told_apart() {
    for (text, meant) in [
        ("n", "N"),
        ("cl", "Cl"),
        ("13C", "13C"),
        ("o-", "O-"),
        ("Fe3+", "Fe3+"),
        ("C.", "C."),
        ("OH", "O"),
        ("NH", "N"),
        ("NH3+", "N+"),
        ("CH3", "C"),
        ("Th", "Th"),
        ("*", "A"),
        ("Ph", "group Ph"),
        ("ph", "group Ph"),
        ("boc", "group Boc"),
        ("CN", "group CN"),
        ("cn", "group CN"),
        ("Cn", "Cn"),
        ("CO2H", "group CO2H"),
        ("Zz", "nothing"),
        ("", "nothing"),
        ("H", "H"),
        ("Hg", "Hg"),
        ("C5000", "nothing"),
        ("C500+", "nothing"),
    ] {
        assert_eq!(typed(text, true), meant, "{text}");
    }
    // Acetyl and tosyl on a chain, actinium and tennessine alone.
    assert_eq!([typed("Ac", true), typed("Ts", true)], ["group Ac", "group Ts"]);
    assert_eq!([typed("Ac", false), typed("Ts", false)], ["Ac", "Ts"]);
}

/// Three molecules of two atoms, and an arrow that is not chosen.
fn three() -> (Struct, Selection) {
    let mut s = Struct::default();
    for (x, y, wide) in [(0.0, 0.0, 1.0), (2.0, 3.0, 2.0), (9.0, 1.0, 1.0)] {
        let a = s.atoms.add(Atom::new("C", v2(x, y)));
        let b = s.atoms.add(Atom::new("C", v2(x + wide, y)));
        s.bonds.add(Bond::new(a, b, BondKind::Single, BondStereo::None));
    }
    // One atom of a molecule stands for all of it.
    (s, Selection::from([Item::Atom(0), Item::Atom(2), Item::Atom(3), Item::Atom(5)]))
}

#[test]
fn molecules_are_put_in_line_whole() {
    let (mut s, sel) = three();
    s.arrange(&sel, Arrange::Left);
    let xs: Vec<f64> = s.atoms.values().map(|a| a.pos.x).collect();
    assert_eq!(xs, [0.0, 1.0, 0.0, 2.0, 0.0, 1.0]);
    let (mut s, sel) = three();
    s.arrange(&sel, Arrange::Middle);
    assert!(s.atoms.values().all(|a| (a.pos.y - 1.5).abs() < 1e-9));
    assert_eq!(s.atoms.values().next().unwrap().pos.x, 0.0);
}

#[test]
fn gaps_are_made_even() {
    let (mut s, sel) = three();
    s.arrange(&sel, Arrange::Across);
    let xs: Vec<f64> = s.atoms.values().map(|a| a.pos.x).collect();
    assert_eq!(xs, [0.0, 1.0, 4.0, 6.0, 9.0, 10.0]);
    let two = Selection::from([Item::Atom(0), Item::Atom(2)]);
    let before = s.clone();
    s.arrange(&two, Arrange::Down);
    assert_eq!(
        s.atoms.values().map(|a| a.pos).collect::<Vec<_>>(),
        before.atoms.values().map(|a| a.pos).collect::<Vec<_>>()
    );
}
