//! What 3D optimization and Haworth projections look like.

use std::f64::consts::PI;

use ketch_core::editor::{Editor, Pointer, Tool};
use ketch_core::geom::v2;
use ketch_core::model::*;
use ketch_core::scene::{Options, Scene};
use ketch_core::shape::{Chain, NoShape};
use ketch_core::{library, mol};

fn sugar(group: &str, name: &str) -> Struct {
    let records = mol::read_sdf(library::STRUCTURES);
    let is = |r: &&mol::SdfRecord| {
        r.prop("group") == Some(group) && r.molfile.trim_start().starts_with(name)
    };
    let record = records.iter().find(is).expect("it is in the library");
    let mut s = mol::read(record.molfile.trim_start_matches(['\r', '\n'])).unwrap();
    s.rescale();
    s
}

fn place(s: &Struct, id: Id) -> [f64; 3] {
    let a = s.atoms.get(id).unwrap();
    [a.pos.x, -a.pos.y, a.z]
}

/// The ring with its O first, one way around.
fn ring(s: &Struct) -> Vec<Id> {
    let near = |id: Id| -> Vec<Id> {
        let other = |b: Id| {
            let b = s.bonds.get(b).unwrap();
            if b.begin == id { b.end } else { b.begin }
        };
        s.bonds_of(id).into_iter().map(other).collect()
    };
    let o = s.atoms.iter().find(|(id, a)| a.label == "O" && near(*id).len() == 2).unwrap().0;
    fn on(path: &mut Vec<Id>, near: &dyn Fn(Id) -> Vec<Id>) -> bool {
        let (first, last) = (path[0], *path.last().unwrap());
        for next in near(last) {
            if next == first && path.len() > 2 {
                return true;
            }
            if !path.contains(&next) {
                path.push(next);
                if on(path, near) {
                    return true;
                }
                path.pop();
            }
        }
        false
    }
    let mut path = vec![o];
    assert!(on(&mut path, &near));
    path
}

fn near_oxygens(s: &Struct, id: Id) -> usize {
    let is_oxygen = |o: &Id| s.atoms.get(*o).unwrap().label == "O";
    s.atoms.ids().filter(is_oxygen).filter(|o| s.bond_between(*o, id).is_some()).count()
}

fn torsion(p: [[f64; 3]; 4]) -> f64 {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    };
    let (a, b, c) = (sub(p[1], p[0]), sub(p[2], p[1]), sub(p[3], p[2]));
    let (n, m) = (cross(a, b), cross(b, c));
    (dot(b, b).sqrt() * dot(a, m)).atan2(dot(n, m)) * 180.0 / PI
}

#[test]
fn glucose_is_a_chair_with_its_oxygen_at_the_back_right() {
    let mut s = sugar("beta-D-Sugars", "beta-D-Glucopyranose");
    s.optimize_3d(&s.components()).unwrap();
    let ring = ring(&s);
    assert_eq!(ring.len(), 6);
    let at = |k: usize| place(&s, ring[k % 6]);
    for k in 0..6 {
        let t = torsion([at(k), at(k + 1), at(k + 2), at(k + 3)]);
        let next = torsion([at(k + 1), at(k + 2), at(k + 3), at(k + 4)]);
        assert!((40.0..75.0).contains(&t.abs()), "{t}");
        assert!(t * next < 0.0, "up and down in turn");
    }
    let middle = [0, 1, 2].map(|i| (0..6).map(|k| at(k)[i]).sum::<f64>() / 6.0);
    assert!(at(0)[0] > middle[0] && at(0)[1] > middle[1] && at(0)[2] < middle[2]);
    // Beta: everything points outward, which only the right chair does.
    for k in 1..6 {
        let out = s.bonds_of(ring[k]).into_iter().map(|b| s.bonds.get(b).unwrap());
        let ends = out.map(|b| if b.begin == ring[k] { b.end } else { b.begin });
        for end in ends.filter(|e| !ring.contains(e)) {
            let t = torsion([at(k + 4), at(k + 5), at(k), place(&s, end)]);
            assert!(t.abs() > 140.0, "{k}: {t}");
        }
    }
    assert!(s.bonds.values().all(|b| b.stereo == BondStereo::None), "depth says it all");
}

#[test]
fn pyranoses_are_chairs() {
    let mut count = 0;
    for r in mol::read_sdf(library::STRUCTURES) {
        let text = r.molfile.trim_start_matches(['\r', '\n']);
        let name = text.lines().next().unwrap_or_default().trim();
        if !r.prop("group").is_some_and(|g| g.ends_with("a-D-Sugars")) || !name.contains("pyranose")
        {
            continue;
        }
        count += 1;
        let mut s = mol::read(text).unwrap();
        s.rescale();
        s.optimize_3d(&s.components()).unwrap();
        let ring = ring(&s);
        let at = |k: usize| place(&s, ring[k % 6]);
        for k in 0..6 {
            let t = torsion([at(k), at(k + 1), at(k + 2), at(k + 3)]);
            let next = torsion([at(k + 1), at(k + 2), at(k + 3), at(k + 4)]);
            assert!(t * next < 0.0 && t.abs() > 30.0, "{name}: {t} {next}");
        }
    }
    assert_eq!(count, 24);
}

#[test]
fn glucose_is_right_left_right_right_in_a_fischer_projection() {
    for (group, name) in [
        ("alpha-D-Sugars", "alpha-D-Glucopyranose"),
        ("Sugars", "alpha-D-Glucopyranose"),
        ("D-Sugars", "D-Glucose"),
    ] {
        let mut s = sugar(group, name);
        s.open_chain(&s.components(), Chain::Fischer).unwrap();
        let mut names: Vec<_> = s.sgroups.values().map(|g| g.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["CH2OH", "CHO"]);
        let mut sides = Vec::new();
        for b in s.bonds.values() {
            let (a, z) = (s.atoms.get(b.begin).unwrap(), s.atoms.get(b.end).unwrap());
            let (c, o) = if a.label == "C" { (a, z) } else { (z, a) };
            if o.label == "O" && (o.pos.y - c.pos.y).abs() < 0.01 {
                sides.push((o.pos.y, if o.pos.x > c.pos.x { 'R' } else { 'L' }));
            }
        }
        sides.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(sides.iter().map(|s| s.1).collect::<String>(), "RLRR", "{group}");
    }
}

#[test]
fn labels_stay_apart_in_3d() {
    let records = mol::read_sdf(library::STRUCTURES);
    for r in records.iter().filter(|r| r.prop("group") == Some("D-Sugars")) {
        let text = r.molfile.trim_start_matches(['\r', '\n']);
        let mut s = mol::read(text).unwrap();
        s.rescale();
        let count = s.atoms.len();
        s.open_chain(&s.components(), Chain::Fischer).unwrap();
        s.optimize_3d(&s.components()).unwrap();
        // The H atoms and the names were for the projection only.
        assert_eq!((s.atoms.len(), s.sgroups.len()), (count, 0));
        let labels: Vec<_> = s.atoms.values().filter(|a| a.label != "C").map(|a| a.pos).collect();
        for (i, a) in labels.iter().enumerate() {
            let near = labels[..i].iter().map(|b| a.dist(*b)).fold(f64::MAX, f64::min);
            assert!(near > 0.5, "{}: {near}", text.lines().next().unwrap());
        }
    }
}

#[test]
fn a_chain_is_not_turned_over() {
    let records = mol::read_sdf(library::STRUCTURES);
    let chains: Vec<_> = records.iter().filter(|r| r.prop("group") == Some("D-Sugars")).collect();
    assert_eq!(chains.len(), 21);
    for r in chains {
        let text = r.molfile.trim_start_matches(['\r', '\n']);
        let mut s = mol::read(text).unwrap();
        s.rescale();
        let wedges = |s: &Struct| -> Vec<_> {
            s.bonds.values().map(|b| (b.stereo, s.pos(b.end).x > s.pos(b.begin).x)).collect()
        };
        let old = wedges(&s);
        s.open_chain(&s.components(), Chain::Zigzag).unwrap();
        assert_eq!(wedges(&s), old, "{}", text.lines().next().unwrap());
    }
}

#[test]
fn what_is_no_single_sugar_does_not_open() {
    // A glycoside has no free OH at its first carbon.
    let mut s = sugar("alpha-D-Sugars", "alpha-D-Glucopyranose");
    let ring = ring(&s);
    let is_first = |id: Id| s.bonds_of(id).len() == 3 && near_oxygens(&s, id) == 2;
    let first = ring.into_iter().find(|id| is_first(*id)).unwrap();
    let oh = s.atoms.ids().find(|o| {
        s.atoms.get(*o).unwrap().label == "O"
            && s.bonds_of(*o).len() == 1
            && s.bond_between(*o, first).is_some()
    });
    let methyl = s.atoms.add(Atom::new("C", v2(20.0, 0.0)));
    s.bonds.add(Bond::new(oh.unwrap(), methyl, BondKind::Single, BondStereo::None));
    assert_eq!(s.open_chain(&s.components(), Chain::Zigzag), Err(NoShape::NoChain));
    for name in ["Benzene", "Cyclohexane"] {
        let records = mol::read_sdf(library::RINGS);
        let r = records.iter().find(|r| r.molfile.trim_start().starts_with(name)).unwrap();
        let mut s = mol::read(r.molfile.trim_start_matches(['\r', '\n'])).unwrap();
        let old = s.clone();
        assert_eq!(s.open_chain(&s.components(), Chain::Fischer), Err(NoShape::NoChain));
        assert!(s == old);
    }
}

#[test]
fn haworth_has_alpha_below_and_beta_above() {
    for (group, sign) in [("alpha-D-Sugars", -1.0), ("beta-D-Sugars", 1.0)] {
        let mut s = sugar(group, &format!("{}-D-Glucopyranose", &group[..group.len() - 9]));
        s.haworth(&s.components()).unwrap();
        // C1 is on the right, and its OH straight above or below.
        let ring = ring(&s);
        let right = |a: &&Id| (s.pos(**a).x * 1e6) as i64;
        let c1 = *ring.iter().max_by_key(right).unwrap();
        let oh = s.bonds_of(c1).into_iter().map(|b| s.bonds.get(b).unwrap());
        let mut oh = oh.map(|b| if b.begin == c1 { b.end } else { b.begin });
        let oh = oh.find(|a| !ring.contains(a)).unwrap();
        let (c1, oh) = (place(&s, c1), place(&s, oh));
        assert!((oh[0] - c1[0]).abs() < 1e-6);
        assert!((oh[1] - c1[1]) * sign > 0.5, "{group}");
    }
}

#[test]
fn what_cannot_be_kept_is_refused() {
    let mut s = Struct::default();
    for x in 0..3 {
        s.atoms.add(Atom::new("C", v2(f64::from(x), 0.0)));
    }
    s.bonds.add(Bond::new(0, 1, BondKind::Single, BondStereo::None));
    s.bonds.add(Bond::new(1, 2, BondKind::Single, BondStereo::None));
    assert_eq!(s.clone().haworth(&s.components()), Err(NoShape::NoSugar));
    // An allene with a wedge.
    let mut s = Struct::default();
    for (label, x, y) in
        [("C", 0., 0.), ("C", 1., 0.), ("C", 2., 0.), ("F", -0.5, 0.9), ("F", 2.5, 0.9)]
    {
        s.atoms.add(Atom::new(label, v2(x, y)));
    }
    s.bonds.add(Bond::new(0, 1, BondKind::Double, BondStereo::None));
    s.bonds.add(Bond::new(1, 2, BondKind::Double, BondStereo::None));
    s.bonds.add(Bond::new(0, 3, BondKind::Single, BondStereo::Up));
    s.bonds.add(Bond::new(2, 4, BondKind::Single, BondStereo::None));
    let before = s.clone();
    assert_eq!(s.optimize_3d(&s.components()), Err(NoShape::Axial));
    assert!(s == before);
}

#[test]
fn a_drag_turns_and_one_undo_takes_it_back() {
    let mut e = Editor::default();
    let flat = sugar("alpha-D-Sugars", "alpha-D-Glucopyranose");
    e.open(flat.clone());
    e.optimize_3d().unwrap();
    let shape = e.doc.clone();
    e.undo();
    assert!(e.doc == flat);
    e.redo();
    e.choose(Tool::Turn);
    let from = e.doc.bounds().unwrap().center();
    let at = |x: f64| Pointer { at: from + v2(x, 0.0), ..Pointer::default() };
    e.press(&at(0.0));
    e.release(&at(0.0));
    assert!(e.doc == shape, "a click changes nothing");
    e.press(&at(0.0));
    for x in [0.5, 1.0, 2.0] {
        e.drag(&at(x), 0.02);
    }
    e.release(&at(2.0));
    assert!(e.doc != shape);
    e.undo();
    assert!(e.doc == shape);
}

/// A flat drawing from bonds between carbons; double ones are negative.
fn carbons(at: &[(f64, f64)], bonds: &[(i32, i32)]) -> Struct {
    let mut s = Struct::default();
    let ids: Vec<Id> = at.iter().map(|(x, y)| s.atoms.add(Atom::new("C", v2(*x, *y)))).collect();
    for (a, b) in bonds {
        let kind = if *b < 0 { BondKind::Double } else { BondKind::Single };
        s.bonds.add(Bond::new(
            ids[*a as usize],
            ids[b.unsigned_abs() as usize],
            kind,
            BondStereo::None,
        ));
    }
    s
}

fn hexagon() -> Vec<(f64, f64)> {
    (0..6).map(|i| (i as f64 * PI / 3.0).sin_cos()).collect()
}

const HEXAGON: [(i32, i32); 6] = [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0)];

/// How many wavy bonds 3D optimization makes of it, and whether it has depth.
fn wavy(s: &Struct) -> (usize, bool) {
    let mut s = s.clone();
    s.optimize_3d(&s.components()).unwrap();
    let is_wavy = |b: &&Bond| b.stereo == BondStereo::Either;
    (s.bonds.values().filter(is_wavy).count(), s.atoms.values().any(|a| a.z.abs() > 0.1))
}

#[test]
fn only_centers_that_are_open_get_wavy_bonds() {
    let with = |more: &[(f64, f64)], bonds: &[(i32, i32)]| {
        let at = [hexagon(), more.to_vec()].concat();
        carbons(&at, &[&HEXAGON[..], bonds].concat())
    };
    let methyl = (0.0, 2.0);
    assert_eq!(wavy(&with(&[methyl], &[(0, 6)])), (0, true), "methylcyclohexane");
    let both = with(&[methyl, (0.0, -2.0)], &[(0, 6), (3, 7)]);
    assert_eq!(wavy(&both), (2, false), "1,4-dimethylcyclohexane");
    // The one-atom bridge goes from 0 to 3.
    let bridge = (0.2, 0.1);
    assert_eq!(wavy(&with(&[bridge], &[(0, 6), (3, 6)])), (0, true), "norbornane");
    let at = [hexagon(), vec![bridge]].concat();
    let mut ene = HEXAGON.to_vec();
    ene[1] = (1, -2);
    ene.extend([(0, 6), (3, 6)]);
    assert_eq!(wavy(&carbons(&at, &ene)), (0, true), "norbornene");
    let top = with(&[bridge, (1.0, 0.6)], &[(0, 6), (3, 6), (6, 7)]);
    assert_eq!(wavy(&top), (0, true), "7-methylnorbornane");
    // Syn or anti to the double bond.
    let at = [hexagon(), vec![bridge, (1.0, 0.6)]].concat();
    ene.push((6, 7));
    assert!(wavy(&carbons(&at, &ene)).0 > 0, "7-methylnorbornene");
    let side = with(&[bridge, (1.8, 1.0)], &[(0, 6), (3, 6), (1, 7)]);
    assert!(wavy(&side).0 > 0, "2-methylnorbornane");
    // Two rings with a side in common, one of three atoms: only cis.
    let small = with(&[(1.9, 1.0)], &[(1, 6), (2, 6)]);
    assert_eq!(wavy(&small), (0, true), "norcarane");
    let mut s = small;
    s.optimize_3d(&s.components()).unwrap();
    // The ring of three is to one side of both: 0 and 3 are on the other.
    let p: Vec<_> = s.atoms.ids().map(|id| place(&s, id)).collect();
    let turned = torsion([p[0], p[1], p[2], p[3]]);
    assert!(turned.abs() < 40.0, "{turned}");
}

/// C is written where two bonds look like one, but not for how a molecule is turned.
#[test]
fn no_carbon_is_written_where_the_bonds_only_look_straight() {
    let mut s = carbons(&[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)], &[(0, 1), (1, 2)]);
    let middle = s.atoms.ids().nth(1).unwrap();
    let is_written = |s: &Struct| Scene::new(s, &Options::default()).labels.contains_key(&middle);
    assert!(is_written(&s));
    s.atoms.get_mut(middle).unwrap().z = 0.6;
    assert!(!is_written(&s));
}
