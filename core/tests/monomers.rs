//! Monomers: the library, chains, joining and KET.

use std::collections::BTreeSet;
use std::rc::Rc;

use ketcher_core::edit::Selection;
use ketcher_core::editor::{Editor, Pointer, Request, Tool};
use ketcher_core::geom::{Vec2, v2};
use ketcher_core::ket;
use ketcher_core::model::{Id, Struct};
use ketcher_core::monomers::{Class, Kinds, Library};
use ketcher_core::scene::{Item, Options};

fn piece(alias: &str, class: Class) -> Struct {
    let l = Library::get();
    let find = |e: &&ketcher_core::monomers::Entry| {
        e.alias == alias && e.kind.class == class && !e.is_preset && e.kind.choices == 0
    };
    l.piece(l.entries.iter().find(find).unwrap())
}
fn preset(name: &str) -> Struct {
    let l = Library::get();
    l.piece(l.entries.iter().find(|e| e.is_preset && e.alias == name).unwrap())
}
fn chain(letters: &str) -> Struct {
    let mut s = Struct::default();
    for c in letters.chars() {
        s.append(&piece(&c.to_string(), Class::Peptide), None);
    }
    s
}
fn at(p: Vec2) -> Pointer {
    Pointer { at: p, ..Pointer::default() }
}
fn drag(e: &mut Editor, from: Vec2, to: Vec2) {
    e.hover(&at(from));
    e.press(&at(from));
    e.drag(&at(from.lerp(to, 0.5)), 0.025);
    e.drag(&at(to), 0.025);
    e.release(&at(to));
}

#[test]
fn the_library_has_what_ketcher_lists() {
    let l = Library::get();
    let count = |c: Class| {
        l.entries
            .iter()
            .filter(|e| e.kind.class == c && !e.is_preset && e.kind.choices == 0)
            .count()
    };
    assert_eq!(count(Class::Sugar), 202);
    assert_eq!(count(Class::Base), 162);
    assert_eq!(count(Class::Phosphate), 35);
    assert_eq!(count(Class::Peptide), 333);
    assert_eq!(count(Class::Chem), 88);
    let first: Vec<&str> = l
        .entries
        .iter()
        .filter(|e| e.kind.class == Class::Peptide)
        .take(9)
        .map(|e| e.alias.as_str())
        .collect();
    assert_eq!(first, ["A", "1Nal", "2Nal", "3Pal", "4Pal", "Abu", "Ala-al", "Ala-ol", "bAla"]);
    // Everything can be put on the canvas.
    for e in &l.entries {
        let s = l.piece(e);
        assert!(!s.monomers.is_empty(), "{}", e.alias);
        let kinds = Kinds::of(&s);
        assert!(s.monomers.values().all(|m| !kinds.get(m).is_unresolved), "{}", e.alias);
    }
}

#[test]
fn a_chain_grows_from_n_to_c() {
    let s = chain("ACD");
    assert_eq!((s.monomers.len(), s.links.len(), s.chains().len()), (3, 2, 1));
    let places: Vec<_> = s.places(&Kinds::of(&s)).into_values().collect();
    assert_eq!(places.iter().map(|p| p.number).collect::<Vec<_>>(), [Some(1), Some(2), Some(3)]);
    assert_eq!(places.iter().map(|p| p.end).collect::<Vec<_>>(), [Some("N"), None, Some("C")]);
}

#[test]
fn nucleotides_are_counted_on_their_bases() {
    let mut s = Struct::default();
    for name in ["A", "C", "G"] {
        s.append(&preset(name), None);
    }
    assert_eq!((s.monomers.len(), s.links.len()), (9, 8));
    let kinds = Kinds::of(&s);
    let places = s.places(&kinds);
    let class = |id: &Id| kinds.get(s.monomers.get(*id).unwrap()).class;
    let numbers: Vec<_> =
        places.iter().filter_map(|(id, p)| Some((class(id), p.number?))).collect();
    assert_eq!(numbers, [(Class::Base, 1), (Class::Base, 2), (Class::Base, 3)]);
    let ends: Vec<_> = places.iter().filter_map(|(id, p)| Some((class(id), p.end?))).collect();
    assert_eq!(ends, [(Class::Sugar, "5'"), (Class::Sugar, "3'")]);
}

#[test]
fn dragging_from_one_to_another_joins_them() {
    let mut e = Editor::new(Struct::default(), Options::default());
    let lone = [("A", 0.0), ("C", 3.0), ("D", 6.0)];
    for (alias, x) in lone {
        e.choose(Tool::Monomer(Rc::new(piece(alias, Class::Peptide))));
        e.press(&at(v2(x, 0.0)));
        e.release(&at(v2(x, 0.0)));
    }
    assert_eq!(e.doc.monomers.len(), 3);
    e.choose(Tool::Link { hydrogen: false });
    drag(&mut e, v2(0.0, 0.0), v2(3.0, 0.1));
    drag(&mut e, v2(3.0, 0.0), v2(6.0, 0.0));
    let ket = ket::write(&e.doc);
    assert_eq!(e.doc.links.len(), 2);
    assert_eq!(ket.matches("\"attachmentPointId\": \"R2\"").count(), 2);
    assert_eq!(ket.matches("\"attachmentPointId\": \"R1\"").count(), 2);
    // Not twice.
    drag(&mut e, v2(3.0, 0.0), v2(0.0, 0.0));
    assert!(matches!(e.requests.pop(), Some(Request::Refuse(_))));
    e.choose(Tool::Link { hydrogen: true });
    drag(&mut e, v2(0.0, 0.0), v2(6.0, 0.0));
    assert_eq!(e.doc.links.len(), 3);
    e.undo();
    assert_eq!(e.doc.links.len(), 2);

    // A sugar and an amino acid could be joined in several ways.
    e.choose(Tool::Monomer(Rc::new(piece("R", Class::Sugar))));
    e.press(&at(v2(0.0, 3.0)));
    e.release(&at(v2(0.0, 3.0)));
    e.choose(Tool::Link { hydrogen: false });
    drag(&mut e, v2(0.0, 0.0), v2(0.0, 3.0));
    assert!(matches!(e.requests.pop(), Some(Request::Joint(..))));
}

#[test]
fn parts_of_a_chain_move_copy_and_go() {
    let mut e = Editor::new(chain("ACDE"), Options::default());
    let ids: Vec<Id> = e.doc.monomers.ids().collect();
    let part: BTreeSet<Id> = ids[1..3].iter().copied().collect();
    let sel = e.doc.select_monomers(&part);
    assert_eq!(sel.len(), 3);
    let copy = e.doc.copy(&sel);
    assert_eq!((copy.monomers.len(), copy.links.len()), (2, 1));
    let kinds = Kinds::of(&copy);
    assert!(copy.monomers.values().all(|m| !kinds.get(m).is_unresolved));
    assert_eq!(e.doc.paste(&copy).len(), 3);
    assert_eq!(e.doc.links.len(), 4);

    let before = e.doc.monomers.get(ids[1]).unwrap().pos;
    e.doc.move_by(&sel, v2(0.0, 2.0));
    assert_eq!(e.doc.monomers.get(ids[1]).unwrap().pos, before + v2(0.0, 2.0));
    e.doc.delete(&Selection::from([Item::Monomer(ids[0])]));
    assert_eq!((e.doc.monomers.len(), e.doc.links.len()), (5, 3));
}

#[test]
fn ket_keeps_monomers() {
    let mut s = chain("ACD");
    s.append(&preset("A"), None);
    let text = ket::write(&s);
    let back = ket::read(&text).unwrap();
    assert_eq!((back.monomers.len(), back.links.len()), (6, 5));
    assert_eq!(ket::write(&back), text);
}

#[test]
fn chains_are_laid_out_in_rows() {
    let mut s = chain("ACDEFG");
    s.arrange_in_rows(4);
    let at: Vec<Vec2> = s.monomers.values().map(|m| m.pos).collect();
    assert_eq!((at[0], at[3], at[4]), (v2(1.25, 1.25), v2(5.75, 1.25), v2(1.25, 2.75)));
    let kinds = Kinds::of(&s);
    let ways: Vec<usize> = s.links.values().map(|l| s.link_way(l, &kinds, true).len()).collect();
    assert_eq!(ways, [2, 2, 2, 6, 2]);

    let mut s = Struct::default();
    for name in ["A", "C", "G"] {
        s.append(&preset(name), None);
    }
    s.arrange_in_rows(4);
    let kinds = Kinds::of(&s);
    let of = |c: Class| s.monomers.values().filter(move |m| kinds.get(m).class == c);
    let bases: Vec<Vec2> = of(Class::Base).map(|m| m.pos).collect();
    assert_eq!(bases, [v2(1.25, 2.75), v2(4.25, 2.75), v2(1.25, 6.3)]);
}
