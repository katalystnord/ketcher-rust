//! Names of folded groups: lowered counts, and turned around on the left.

use ketcher_core::editor::*;
use ketcher_core::geom::{Rect, Vec2, v2};
use ketcher_core::library;
use ketcher_core::model::*;
use ketcher_core::scene::{Form, Item, Mark, Options, Scene};

/// A carbon with this group of the library on a bond in this direction.
fn bonded(name: &str, dir: Vec2) -> Struct {
    let groups = library::read(library::FUNCTIONAL_GROUPS);
    let t = groups.iter().find(|t| t.name == name).expect("in the library");
    let mut s = t.mol.clone();
    let group = s.sgroups.values().next().unwrap().clone();
    let (at, center) = (s.contracted_atom(&group).unwrap(), s.contracted_pos(&group));
    let c = s.atoms.add(Atom::new("C", center - dir * 1.5));
    s.bonds.add(Bond::new(c, at, BondKind::Single, BondStereo::None));
    s
}

/// The pieces of the label with their boxes, from left to right.
fn pieces(s: &Struct) -> Vec<(String, Rect)> {
    let group = s.sgroups.values().next().unwrap();
    let item = Item::Atom(s.contracted_atom(group).unwrap());
    let scene = Scene::new(s, &Options::default());
    let marks = scene.marks.iter().filter(|m| m.item == item);
    marks
        .filter_map(|m| match &m.form {
            Form::Text { text, .. } => Some((text.clone(), m.form.bounds().unwrap())),
            _ => None,
        })
        .collect()
}

fn label(s: &Struct) -> String {
    pieces(s).into_iter().map(|p| p.0).collect()
}

const RIGHT: Vec2 = Vec2 { x: 1.0, y: 0.0 };

#[test]
fn a_formula_is_turned_on_the_left() {
    let names = [
        ("NO2", "O2N"),
        ("CO2Et", "EtO2C"),
        ("CO2tBu", "tBuO2C"),
        ("CONH2", "H2NOC"),
        ("CF3", "F3C"),
        ("OMe", "MeO"),
        ("SO3H", "HO3S"),
        ("SO2Cl", "ClO2S"),
        ("CN", "NC"),
        ("SCN", "NCS"),
        ("NHPh", "PhHN"),
    ];
    for (name, turned) in names {
        assert_eq!(label(&bonded(name, RIGHT)), name);
        assert_eq!(label(&bonded(name, v2(-0.866, 0.5))), turned);
        assert_eq!(label(&bonded(name, v2(0.0, 1.0))), name);
    }
}

#[test]
fn a_name_is_never_turned() {
    let groups = library::read(library::FUNCTIONAL_GROUPS);
    let names = ["Boc", "FMOC", "TBDMS", "TBDPS", "TMS", "Cbz", "Ph", "Ac", "Indole", "Mes", "iPr"];
    for name in names {
        assert!(groups.iter().any(|t| t.name == name));
        assert_eq!(pieces(&bonded(name, -RIGHT)).len(), 1, "{name}");
        assert_eq!(label(&bonded(name, -RIGHT)), name);
    }
    // Looks like boron, oxygen and carbon, but there is no boron in it.
    let mut s = bonded("Boc", -RIGHT);
    s.sgroups.values_mut().for_each(|g| g.name = "BOC".into());
    assert_eq!(label(&s), "BOC");
}

#[test]
fn what_is_in_parentheses_stays_together() {
    let mut s = bonded("tBu", -RIGHT);
    s.sgroups.values_mut().for_each(|g| g.name = "C(CH3)3".into());
    assert_eq!(label(&s), "(CH3)3C");
}

#[test]
fn the_bond_ends_at_the_atom_and_counts_are_low() {
    for dir in [RIGHT, -RIGHT, v2(0.0, -1.0)] {
        let s = bonded("NO2", dir);
        let center =
            s.contracted_pos(s.sgroups.values().next().unwrap()) * Options::default().scale;
        let p = pieces(&s);
        let of = |t: &str| p.iter().find(|p| p.0 == t).unwrap().1;
        assert!((of("N").center().x - center.x).abs() < 1e-6);
        assert!(of("2").center().y > of("N").center().y);
        assert!(of("O").max.x <= of("2").min.x + 1e-6);
    }
}

#[test]
fn a_turned_label_is_found_where_it_is_drawn() {
    let s = bonded("NO2", -RIGHT);
    let o = pieces(&s)[0].1.center() * (1.0 / Options::default().scale);
    let id = s.sgroups.ids().next().unwrap();
    let mut e = Editor::new(s, Options::default());
    e.choose(Tool::Select(SelectMode::Rectangle));
    e.hover(&Pointer { at: o, ..Default::default() });
    assert_eq!(e.hover, Some(Item::SGroup(id)));
}

#[test]
fn labels_of_groups_are_not_bold() {
    for name in ["NO2", "Boc"] {
        let scene = Scene::new(&bonded(name, RIGHT), &Options::default());
        let is_bold = |m: &&Mark| matches!(&m.form, Form::Text { style, .. } if style.bold);
        assert_eq!(scene.marks.iter().filter(is_bold).count(), 0, "{name}");
    }
}

#[test]
fn bonds_of_an_open_group_show_in_the_styles_of_journals() {
    // Font sizes and bond lengths of ACS, RSC and a slide, in pixels.
    for (font_size, scale) in [(13.33, 19.2), (9.33, 16.27), (21.33, 32.0), (13.0, 40.0)] {
        for turn in 0..12 {
            let mut s = bonded("NO2", Vec2::from_angle(f64::from(turn) * 30f64.to_radians()));
            let all: Vec<Id> = s.sgroups.ids().collect();
            all.into_iter().for_each(|g| s.set_expanded(g, true));
            let o = Options { font_size, sub_size: 0.75 * font_size, scale, ..Options::default() };
            let scene = Scene::new(&s, &o);
            for id in s.bonds.ids() {
                let marks = scene.marks.iter().filter(|m| m.item == Item::Bond(id));
                let r = marks.filter_map(|m| m.form.bounds()).reduce(Rect::union).unwrap();
                let long = r.width().hypot(r.height());
                assert!(long > 0.2 * scale, "{font_size} {scale} turn {turn}: {long}");
            }
        }
    }
}
