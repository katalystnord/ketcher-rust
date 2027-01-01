//! Tools driven by a pretend pointer.

use std::rc::Rc;

use ketcher_core::edit::Template;
use ketcher_core::editor::*;
use ketcher_core::geom::{Vec2, v2};
use ketcher_core::library;
use ketcher_core::model::*;
use ketcher_core::scene::{Item, Options};

const PX: f64 = 1.0 / 40.0;

fn at(x: f64, y: f64) -> Pointer {
    Pointer { at: v2(x, y), ..Default::default() }
}
fn click(e: &mut Editor, x: f64, y: f64) {
    e.hover(&at(x, y));
    e.press(&at(x, y));
    e.release(&at(x, y));
}
fn drag(e: &mut Editor, from: Pointer, to: Pointer) {
    e.press(&from);
    for i in 1..=5 {
        let p = from.at.lerp(to.at, f64::from(i) / 5.0);
        e.drag(&Pointer { at: p, ..to }, PX);
    }
    e.release(&to);
}
fn atom(label: &str) -> Tool {
    Tool::Atom(Box::new(Atom::new(label, Vec2::default())))
}
const SINGLE: Tool = Tool::Bond { kind: BondKind::Single, stereo: BondStereo::None };

fn template(file: &str, name: &str) -> Rc<Template> {
    library::read(file).into_iter().find(|t| t.name == name).expect("in the file")
}
fn benzene() -> Tool {
    Tool::Template(template(library::RINGS, "Benzene"))
}

#[test]
fn sdf_value_right_before_the_end_marker() {
    let one = "A\n\n\n  0  0\nM  END\n> <x>\n1\n";
    let two = one.replace("> <x>", "\n> <x>\n\n> <y>");
    let records = ketcher_core::mol::read_sdf(&format!("{one}$$$$\n{two}\n$$$$\n{one}"));
    let x: Vec<_> = records.iter().map(|r| r.props.len()).collect();
    assert_eq!(x, [1, 2, 1]);
    assert_eq!(records[1].prop("y"), Some("1"));
}

#[test]
fn libraries_are_complete() {
    let count = |f| library::read(f).len();
    let files = [library::RINGS, library::STRUCTURES, library::FUNCTIONAL_GROUPS];
    for f in files.into_iter().chain([library::SALTS_AND_SOLVENTS]) {
        assert_eq!(count(f), f.matches("$$$$").count());
    }
    let groups = library::read(library::FUNCTIONAL_GROUPS);
    assert!(groups.iter().all(|t| t.name.len() < 20 && t.atom.is_some()));
}

/// The first molecule anyone draws.
#[test]
fn draw_ethanol_with_the_mouse() {
    let mut e = Editor::default();
    e.choose(SINGLE);
    click(&mut e, 0.0, 0.0);
    assert_eq!((e.doc.atoms.len(), e.doc.bonds.len()), (2, 1));
    let right = e.doc.atoms.values().map(|a| a.pos).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    click(&mut e, right.x, right.y);
    assert_eq!((e.doc.atoms.len(), e.doc.bonds.len()), (3, 2));
    e.choose(atom("O"));
    let end = e.doc.atoms.values().map(|a| a.pos).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    click(&mut e, end.x, end.y);
    assert_eq!(e.doc.atoms.values().filter(|a| a.label == "O").count(), 1);
    for _ in 0..3 {
        e.undo();
    }
    assert!(e.doc.is_empty() && !e.can_undo());
    for _ in 0..3 {
        e.redo();
    }
    assert_eq!(e.doc.atoms.len(), 3);
}

#[test]
fn bonds_snap_and_join_atoms() {
    let mut e = Editor::default();
    e.choose(SINGLE);
    drag(&mut e, at(0.0, 0.0), at(2.0, 0.1));
    let ends: Vec<Vec2> = e.doc.atoms.values().map(|a| a.pos).collect();
    assert!(ends[1].dist(v2(1.0, 0.0)) < 1e-9, "{ends:?}");
    e.choose(atom("N"));
    click(&mut e, 1.0, 1.0);
    e.choose(SINGLE);
    drag(&mut e, at(1.0, 0.0), at(1.05, 0.95));
    assert_eq!((e.doc.atoms.len(), e.doc.bonds.len()), (3, 2));
}

#[test]
fn benzene_on_nothing_on_a_bond_and_on_an_atom() {
    let mut e = Editor::default();
    e.choose(benzene());
    click(&mut e, 0.0, 0.0);
    let b = e.doc.bonds.values().next().unwrap();
    let mid = e.doc.pos(b.begin).lerp(e.doc.pos(b.end), 0.5);
    click(&mut e, mid.x, mid.y);
    assert_eq!((e.doc.atoms.len(), e.doc.bonds.len()), (10, 11), "naphthalene");
    let bad = e.doc.atoms.ids().filter(|a| e.topology.info(*a).bad_valence).count();
    assert_eq!(bad, 0);
    let mut e = Editor::default();
    e.choose(SINGLE);
    drag(&mut e, at(0.0, 0.0), at(1.0, 0.0));
    e.choose(benzene());
    drag(&mut e, at(1.0, 0.0), at(3.0, 0.0));
    assert_eq!((e.doc.atoms.len(), e.doc.bonds.len()), (8, 8), "through a new bond");
}

#[test]
fn chain_counts_its_length() {
    let mut e = Editor::default();
    e.choose(Tool::Chain);
    drag(&mut e, at(0.0, 0.0), at(4.5, 0.0));
    assert_eq!((e.doc.atoms.len(), e.doc.bonds.len()), (6, 5));
}

#[test]
fn select_move_copy_and_join() {
    let mut e = Editor::default();
    e.choose(benzene());
    click(&mut e, 0.0, 0.0);
    e.choose(Tool::Select(SelectMode::Rectangle));
    drag(&mut e, at(-2.0, -2.0), at(2.0, 2.0));
    assert_eq!(e.selection.len(), 12);
    let a = e.doc.atoms.values().next().unwrap().pos;
    let to = a + v2(5.0, 0.0);
    let ctrl = Pointer { at: to, ctrl: true, ..Default::default() };
    drag(&mut e, Pointer { ctrl: true, ..at(a.x, a.y) }, ctrl);
    assert_eq!((e.doc.atoms.len(), e.selection.len()), (12, 12));
    // Bring the copy back, one ring's width away, so that they share a bond.
    drag(&mut e, at(to.x, to.y), at(a.x + 1.72, a.y + 0.05));
    assert_eq!((e.doc.atoms.len(), e.doc.bonds.len()), (10, 11));
    e.undo();
    assert_eq!(e.doc.atoms.len(), 12);
}

#[test]
fn shift_adds_and_takes_away() {
    let mut e = Editor::default();
    e.choose(Tool::Chain);
    drag(&mut e, at(0.0, 0.0), at(2.5, 0.0));
    e.choose(Tool::Select(SelectMode::Lasso));
    let pos: Vec<Vec2> = e.doc.atoms.values().map(|a| a.pos).collect();
    click(&mut e, pos[0].x, pos[0].y);
    for n in [2, 1] {
        let p = Pointer { shift: true, ..at(pos[1].x, pos[1].y) };
        e.press(&p);
        e.release(&p);
        assert_eq!(e.selection.len(), n);
    }
}

#[test]
fn rotation_handle_turns_in_steps() {
    let mut e = Editor::default();
    e.choose(benzene());
    click(&mut e, 0.0, 0.0);
    e.choose(Tool::Select(SelectMode::Rectangle));
    e.selection = e.doc.select_all();
    let (c, grip) = e.rotation_handle().expect("something to turn");
    let before = e.doc.clone();
    let to = grip.rotate_around(c, 0.8);
    drag(&mut e, at(grip.x, grip.y), at(to.x, to.y));
    for (id, a) in before.atoms.iter() {
        let want = a.pos.rotate_around(c, 45.0_f64.to_radians());
        assert!(e.doc.pos(id).dist(want) < 1e-9);
    }
}

#[test]
fn arrows_shapes_and_their_handles() {
    let mut e = Editor::default();
    e.choose(Tool::Arrow(ArrowMode::OpenAngle));
    drag(&mut e, at(0.0, 0.0), at(3.0, 0.05));
    let end = e.doc.arrows.values().next().unwrap().pos[1];
    assert_eq!(end.y, 0.0, "snaps to the axis");
    drag(&mut e, at(end.x, end.y), at(3.0, 3.0));
    assert_eq!(e.doc.arrows.len(), 1);
    assert_eq!(e.doc.arrows.values().next().unwrap().pos[1], v2(3.0, 3.0));
    e.choose(Tool::Shape(ShapeMode::Ellipse));
    drag(&mut e, at(5.0, 0.0), Pointer { shift: true, ..at(8.0, 2.0) });
    assert_eq!(e.doc.shapes.values().next().unwrap().pos, [v2(5.0, 0.0), v2(7.0, 2.0)]);
    e.choose(Tool::MultitailArrow);
    drag(&mut e, at(10.0, 0.0), at(13.0, 2.0));
    let m = e.doc.multitail_arrows.values().next().unwrap();
    assert_eq!((m.head, m.spine[0].x), (v2(13.0, 1.0), 11.0));
    let text = ketcher_core::ket::write(&e.doc);
    assert_eq!(ketcher_core::ket::read(&text).unwrap().multitail_arrows.len(), 1);
}

#[test]
fn mapping_joins_and_clears_numbers() {
    let mut e = Editor::default();
    e.choose(atom("C"));
    for x in 0..3 {
        click(&mut e, f64::from(x) * 2.0, 0.0);
    }
    e.choose(Tool::Map);
    drag(&mut e, at(0.0, 0.0), at(2.0, 0.0));
    let aam = |e: &Editor| e.doc.atoms.values().map(|a| a.aam).collect::<Vec<_>>();
    assert_eq!(aam(&e), [1, 1, 0]);
    drag(&mut e, at(0.0, 0.0), at(4.0, 0.0));
    assert_eq!(aam(&e), [1, 0, 1]);
    e.choose(Tool::Unmap);
    click(&mut e, 4.0, 0.0);
    assert_eq!(aam(&e), [0, 0, 0]);
}

#[test]
fn tools_apply_to_the_selection_and_to_the_hovered_atom() {
    let mut e = Editor::default();
    e.choose(Tool::Chain);
    drag(&mut e, at(0.0, 0.0), at(2.5, 0.0));
    e.choose(Tool::Select(SelectMode::Rectangle));
    e.selection = e.doc.select_all();
    e.choose(atom("N"));
    assert!(e.doc.atoms.values().all(|a| a.label == "N"));
    assert!(matches!(e.tool, Tool::Select(_)), "the tool in hand stays");
    let p = e.doc.atoms.values().next().unwrap().pos;
    e.hover(&at(p.x, p.y));
    assert!(e.use_on_hover(&atom("O")));
    assert_eq!(e.doc.atoms.values().next().unwrap().label, "O");
    assert!(e.use_on_hover(&Tool::Charge(1)) || e.hover.is_none());
}

#[test]
fn erasing_and_dialog_requests() {
    let mut e = Editor::default();
    e.choose(Tool::Chain);
    drag(&mut e, at(0.0, 0.0), at(2.5, 0.0));
    e.choose(Tool::Select(SelectMode::Rectangle));
    let p = e.doc.atoms.values().next().unwrap().pos;
    e.double_click(&at(p.x, p.y));
    assert!(matches!(e.requests.pop(), Some(Request::Atoms(a)) if a.len() == 1));
    e.choose(Tool::Erase);
    click(&mut e, p.x, p.y);
    assert_eq!(e.doc.atoms.len(), 3);
    drag(&mut e, at(-1.0, -1.0), at(5.0, 5.0));
    e.choose(Tool::SGroup(Brackets::Square));
    let p = e.doc.atoms.values().next().map(|a| a.pos);
    if let Some(p) = p {
        click(&mut e, p.x, p.y);
        assert!(matches!(e.requests.pop(), Some(Request::SGroup { id: None, .. })));
    }
}

#[test]
fn functional_group_attaches_collapsed() {
    let mut e = Editor::default();
    e.choose(SINGLE);
    drag(&mut e, at(0.0, 0.0), at(1.0, 0.0));
    let template = template(library::FUNCTIONAL_GROUPS, "Boc");
    e.choose(Tool::Group { template, lone: false });
    click(&mut e, 1.0, 0.0);
    let g = e.doc.sgroups.values().next().expect("a group");
    assert_eq!((g.kind.as_str(), g.name.as_str()), ("SUP", "Boc"));
    // An atom inside an abbreviation is not changed without asking.
    e.choose(Tool::Select(SelectMode::Rectangle));
    let id = e.doc.sgroups.ids().next().unwrap();
    e.edit(|s| s.set_expanded(id, true));
    let inside = e.doc.sgroups.get(id).unwrap().atoms[1];
    let p = e.doc.pos(inside);
    let count = e.doc.clone();
    e.choose(atom("N"));
    click(&mut e, p.x, p.y);
    assert_eq!(e.requests.pop(), Some(Request::RemoveAbbreviation(id)));
    assert_eq!(e.doc, count);
}

#[test]
fn a_drag_can_be_abandoned() {
    let mut e = Editor::new(Struct::default(), Options::default());
    e.choose(benzene());
    e.press(&at(0.0, 0.0));
    e.drag(&at(3.0, 0.0), PX);
    assert_eq!(e.doc.atoms.len(), 6);
    e.cancel();
    assert!(e.doc.is_empty() && !e.can_undo());
    assert_eq!(e.pick(v2(0.0, 0.0), &|i| matches!(i, Item::Atom(_))), None);
}

#[test]
fn data_groups_follow_their_context() {
    use ketcher_core::model::{Bond, SGroup};
    let mut s = Struct::default();
    let atom =
        |s: &mut Struct, x: f64| s.atoms.add(ketcher_core::model::Atom::new("C", v2(x, 0.0)));
    let ids: Vec<_> = [0.0, 1.0, 2.0, 5.0].map(|x| atom(&mut s, x)).to_vec();
    s.bonds.add(Bond::new(ids[0], ids[1], BondKind::Single, BondStereo::None));
    s.bonds.add(Bond::new(ids[1], ids[2], BondKind::Single, BondStereo::None));
    let sel = s.selection_of(&ids[..2].iter().copied().collect());
    assert_eq!(s.context_of(&sel), "Bond");
    assert_eq!(s.context_of(&s.select_all()), "Multifragment");
    for (context, sizes) in
        [("Atom", vec![1, 1]), ("Bond", vec![2]), ("Fragment", vec![3]), ("Group", vec![2])]
    {
        let mut s = s.clone();
        let like =
            SGroup { context: Some(context.into()), ..SGroup::new(SGroupKind::Data, Vec::new()) };
        let made = s.add_sgroups(&sel, &like);
        let found: Vec<_> = made.iter().map(|g| s.sgroups.get(*g).unwrap().atoms.len()).collect();
        assert_eq!(found, sizes, "{context}");
    }
}

#[test]
fn haptic_bonds_survive_reading_and_writing() {
    let atom = |l: &str, x: f64| serde_json::json!({"label": l, "location": [x, 0.0, 0.0]});
    let ket = serde_json::json!({
        "root": {
            "nodes": [{"$ref": "mol0"}, {"$ref": "mol1"}],
            "connections": [{
                "type": "haptic",
                "endpoint1": {"moleculeId": "mol0", "atomId": "0"},
                "endpoint2": {"moleculeId": "mol1", "attachmentGroupId": "0"},
            }],
        },
        "mol0": {"type": "molecule", "atoms": [atom("Fe", 0.0)]},
        "mol1": {
            "type": "molecule",
            "atoms": [atom("C", 2.0), atom("C", 3.0), atom("C", 4.0)],
            "bonds": [{"type": 1, "atoms": [0, 1]}, {"type": 1, "atoms": [1, 2]}],
            "attachmentGroups": [{"id": "0", "atoms": [1, 2]}],
        },
    });
    let mut s = ketcher_core::ket::read(&ket.to_string()).unwrap();
    let write = |s: &Struct| -> serde_json::Value {
        serde_json::from_str(&ketcher_core::ket::write(s)).unwrap()
    };
    let out = write(&s);
    assert_eq!(out["root"]["connections"], ket["root"]["connections"]);
    assert_eq!(out["mol1"]["attachmentGroups"], ket["mol1"]["attachmentGroups"]);
    // Without one of its atoms the group, and the bond to it, are gone.
    let last = s.atoms.ids().last().unwrap();
    s.delete(&[Item::Atom(last)].into());
    let out = write(&s);
    assert!(out["root"].get("connections").is_none_or(|c| c == &serde_json::json!([])));
    assert!(out["mol1"].get("attachmentGroups").is_none());
}

#[test]
fn structure_selection_takes_whole_molecules() {
    let mut e = Editor::default();
    e.choose(benzene());
    click(&mut e, 0.0, 0.0);
    click(&mut e, 8.0, 0.0);
    assert_eq!(e.doc.atoms.len(), 12);

    // A click anywhere on a ring brings the whole ring, and only that one.
    e.choose(Tool::Select(SelectMode::Structure));
    let near = e.doc.atoms.values().find(|a| a.pos.x < 4.0).expect("the first ring").pos;
    click(&mut e, near.x, near.y);
    let atoms = |e: &Editor| e.selection.iter().filter(|i| matches!(i, Item::Atom(_))).count();
    assert_eq!(atoms(&e), 6);
    let far = e.doc.atoms.iter().find(|(_, a)| a.pos.x > 6.0).expect("the second ring").0;
    assert!(!e.selection.contains(&Item::Atom(far)));

    // A rectangle over the lower half of each ring still takes both whole.
    drag(&mut e, at(-3.0, -2.0), at(11.0, 0.1));
    assert_eq!(atoms(&e), 12);
}

#[test]
fn a_haptic_bond_is_drawn() {
    use ketcher_core::scene::{Form, Item, Options, Scene, Seg};

    let atom = |l: &str, x: f64| serde_json::json!({"label": l, "location": [x, 0.0, 0.0]});
    let ket = serde_json::json!({
        "root": {
            "nodes": [{"$ref": "mol0"}, {"$ref": "mol1"}],
            "connections": [{
                "type": "haptic",
                "endpoint1": {"moleculeId": "mol0", "atomId": "0"},
                "endpoint2": {"moleculeId": "mol1", "attachmentGroupId": "0"},
            }],
        },
        "mol0": {"type": "molecule", "atoms": [atom("Fe", 0.0)]},
        "mol1": {
            "type": "molecule",
            "atoms": [atom("C", 2.0), atom("C", 3.0), atom("C", 4.0)],
            "bonds": [{"type": 1, "atoms": [0, 1]}, {"type": 1, "atoms": [1, 2]}],
            "attachmentGroups": [{"id": "0", "atoms": [1, 2]}],
        },
    });
    let s = ketcher_core::ket::read(&ket.to_string()).unwrap();
    let o = Options::default();
    let scene = Scene::new(&s, &o);
    let lines: Vec<&[Seg]> = scene
        .marks
        .iter()
        .filter(|m| matches!(m.item, Item::Haptic(_)))
        .filter_map(|m| match &m.form {
            Form::Path(segs, _) => Some(segs.as_slice()),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 1, "one line, to the group");
    let [Seg::Move(a), Seg::Line(b)] = lines[0] else { panic!("a line of two points") };
    // It runs from the iron, clear of its label, to the middle of the two
    // atoms of the group: from about 0 to 3.5 bond lengths along.
    assert!((a.y - b.y).abs() < 0.01, "level: {a:?} {b:?}");
    assert!(a.x > 0.0 && a.x < 0.6 * o.scale, "starts clear of Fe: {a:?}");
    assert!((b.x - 3.5 * o.scale).abs() < 0.01, "ends in the middle: {b:?}");
}

#[test]
fn a_group_held_over_an_atom_shows_with_its_atoms() {
    let mut s = Struct::default();
    let a = s.atoms.add(Atom::new("C", v2(0.0, 0.0)));
    let b = s.atoms.add(Atom::new("C", v2(1.0, 0.0)));
    s.bonds.add(Bond::new(a, b, BondKind::Single, BondStereo::None));
    let mut e = Editor::new(s.clone(), Options::default());
    let template = template(library::FUNCTIONAL_GROUPS, "NO2");
    e.choose(Tool::Group { template, lone: false });
    e.hover(&at(5.0, 5.0));
    assert_eq!(e.target(), None);
    assert!(e.ghost.is_some(), "it follows the pointer");
    e.hover(&at(1.0, 0.0));
    assert_eq!(e.target(), Some(Item::Atom(b)));
    e.show_preview(&at(1.0, 0.0));
    let shown = e.preview.clone().expect("a preview");
    assert!(e.ghost.is_none());
    assert_eq!(shown.doc.atoms.len(), 4);
    assert!(shown.doc.sgroups.values().all(|g| !g.is_contracted()));
    // Nothing is changed by looking.
    assert!(e.doc == s && !e.can_undo());
    e.hover(&at(1.02, 0.0));
    assert!(e.preview.is_some());
    e.hover(&at(5.0, 5.0));
    assert!(e.preview.is_none());
    click(&mut e, 1.0, 0.0);
    assert!(e.preview.is_none());
    assert!(e.doc.sgroups.values().all(SGroup::is_contracted), "a click leaves the label");
    assert_eq!(
        e.doc.atoms.values().map(|a| a.pos).collect::<Vec<_>>(),
        shown.doc.atoms.values().map(|a| a.pos).collect::<Vec<_>>()
    );
}
