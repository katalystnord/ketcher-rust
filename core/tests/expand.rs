//! Monomers shown as the atoms they are made of.

use ketcher_core::model::Struct;
use ketcher_core::monomers::{Class, Library};

fn piece(alias: &str, class: Class) -> Struct {
    let l = Library::get();
    let find = |e: &&ketcher_core::monomers::Entry| {
        e.alias == alias && e.kind.class == class && !e.is_preset && e.kind.choices == 0
    };
    l.piece(l.entries.iter().find(find).unwrap())
}

fn peptide(letters: &str) -> Struct {
    let mut s = Struct::default();
    for c in letters.chars() {
        s.append(&piece(&c.to_string(), Class::Peptide), None);
    }
    s
}

#[test]
fn a_monomer_is_made_of_the_atoms_of_its_template() {
    let s = peptide("A");
    let id = s.monomers.ids().next().unwrap();
    assert!(!s.is_expanded(id));
    let drawn = s.monomer_atoms(id).expect("alanine has atoms");
    // Alanine: N, C, H, C, O, O, C, and nothing has been taken away.
    assert_eq!(drawn.atoms.atoms.len(), 7);
    assert_eq!(drawn.atoms.bonds.len(), 6);
    let names: Vec<&str> = drawn.points.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["R1", "R2"]);
    assert!(drawn.points.iter().all(|p| !p.leaving.is_empty()));
}

#[test]
fn a_bond_takes_the_leaving_groups_away() {
    let s = peptide("AA");
    let ids: Vec<_> = s.monomers.ids().collect();
    let first = s.monomer_atoms(ids[0]).unwrap();
    let second = s.monomer_atoms(ids[1]).unwrap();
    // The bond between them uses R2 of the first and R1 of the second, so the
    // leaving group of each goes: alanine loses an OH, and the next one an H.
    assert_eq!(s.points_in_use(ids[0]), ["R2"]);
    assert_eq!(s.points_in_use(ids[1]), ["R1"]);
    assert_eq!(first.atoms.atoms.len(), 6);
    assert_eq!(second.atoms.atoms.len(), 6);
    // Each sits where its monomer is.
    let near = |s: &Struct, drawn: &ketcher_core::expand::Drawn, id| {
        let at = s.monomers.get(id).unwrap().pos;
        drawn.atoms.atoms.values().all(|a| (a.pos - at).len() < 3.0)
    };
    assert!(near(&s, &first, ids[0]) && near(&s, &second, ids[1]));
}

#[test]
fn the_flag_says_which_monomers_are_drawn_out() {
    let mut s = peptide("AC");
    let ids: Vec<_> = s.monomers.ids().collect();
    assert!(s.expanded_monomers().is_empty());
    s.set_monomer_expanded(ids[1], true);
    assert!(s.is_expanded(ids[1]) && !s.is_expanded(ids[0]));
    let shown = s.expanded_monomers();
    assert_eq!(shown.len(), 1);
    assert!(shown.contains_key(&ids[1]));
    // It survives being written to a file and read back.
    let text = ketcher_core::ket::write(&s);
    let back = ketcher_core::ket::read(&text).unwrap();
    let ids: Vec<_> = back.monomers.ids().collect();
    assert!(back.is_expanded(ids[1]) && !back.is_expanded(ids[0]));
    s.set_monomer_expanded(ids[1], false);
    assert!(s.expanded_monomers().is_empty());
}

#[test]
fn a_monomer_shown_as_atoms_is_picked_up_by_its_atoms() {
    use ketcher_core::editor::{Editor, Pointer, SelectMode, Tool};
    use ketcher_core::scene::Item;

    let mut e = Editor::default();
    e.edit(|s| *s = peptide("AC"));
    e.choose(Tool::Select(SelectMode::Rectangle));
    let ids: Vec<_> = e.doc.monomers.ids().collect();
    e.edit(|s| s.set_monomer_expanded(ids[0], true));
    e.refresh();

    // An atom away from the middle of the monomer still picks the monomer.
    let drawn = e.doc.monomer_atoms(ids[0]).unwrap();
    let far = drawn
        .atoms
        .atoms
        .values()
        .max_by(|a, b| {
            let of = |p: ketcher_core::geom::Vec2| p.dist(e.doc.monomers.get(ids[0]).unwrap().pos);
            of(a.pos).total_cmp(&of(b.pos))
        })
        .unwrap()
        .pos;
    assert!(far.dist(e.doc.monomers.get(ids[0]).unwrap().pos) > 1.0, "an atom out on its own");
    let p = Pointer { at: far, ..Default::default() };
    e.hover(&p);
    assert_eq!(e.hover, Some(Item::Monomer(ids[0])));
    e.press(&p);
    e.release(&p);
    assert!(e.selection.contains(&Item::Monomer(ids[0])));
}

#[test]
fn neighbors_make_room_for_a_monomer_and_come_back() {
    let mut s = peptide("AFA");
    let ids: Vec<_> = s.monomers.ids().collect();
    let before = s.clone();
    let x = |s: &Struct, i: usize| s.monomers.get(ids[i]).unwrap().pos.x;
    s.unfold(ids[1], true);
    assert!(s.is_expanded(ids[1]) && !s.is_expanded(ids[0]));
    let (left, right) = (x(&before, 0) - x(&s, 0), x(&s, 2) - x(&before, 2));
    assert!(left > 0.5 && (left - right).abs() < 1e-9, "{left} {right}");
    assert_eq!(x(&s, 1), x(&before, 1));
    s.unfold(ids[1], false);
    for i in 0..3 {
        assert!((x(&s, i) - x(&before, i)).abs() < 1e-9);
    }
}

#[test]
fn a_monomer_becomes_plain_atoms() {
    let mut s = peptide("AAA");
    let ids: Vec<_> = s.monomers.ids().collect();
    s.ungroup_monomer(ids[1]);
    assert_eq!((s.monomers.len(), s.links.len()), (2, 2));
    // Without the hydrogen and the hydroxyl that the two bonds replace.
    assert_eq!(s.atoms.len(), 5);
    s.ungroup_monomer(ids[0]);
    s.ungroup_monomer(ids[2]);
    assert_eq!((s.monomers.len(), s.links.len()), (0, 0));
    // One molecule: a tree has one bond less than it has atoms.
    assert_eq!(s.bonds.len() + 1, s.atoms.len());
}

#[test]
fn monomers_change_to_another_template_where_they_are() {
    let mut s = peptide("ACA");
    let ids: Vec<_> = s.monomers.ids().collect();
    let same = s.same_monomers(ids[0]);
    assert_eq!(same.iter().copied().collect::<Vec<_>>(), [ids[0], ids[2]]);
    let mut value = s.template_of(ids[0]).unwrap().clone();
    value["alias"] = "A_Copy".into();
    // It has lost R2, so the first bond goes and the second stays.
    value["attachmentPoints"].as_array_mut().unwrap().truncate(1);
    s.use_template(&same, "monomerTemplate-A_Copy", &value);
    let names: Vec<_> = s.monomers.values().map(|m| m.alias.as_str()).collect();
    assert_eq!(names, ["A_Copy", "C", "A_Copy"]);
    assert_eq!(s.links.len(), 1);
    assert_eq!(s.unknown.defs.iter().filter(|d| d.0.starts_with("monomerTemplate-A")).count(), 1);
}
