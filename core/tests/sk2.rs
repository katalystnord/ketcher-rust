//! ChemSketch files: made here byte by byte, and one real one.

use ketcher_core::geom::{Vec2, v2};
use ketcher_core::model::*;
use ketcher_core::{ket, scene::Options, sk2, svg};

/// "Acid 190 NA Neg.sk2" of "Sophorolipid MS2 fragmentation pathways" by Benjamin Ingham and James Winterburn, CC BY 4.0,
/// https://doi.org/10.48420/25285918.v1
const REAL: &[u8] = include_bytes!("data/chemsketch.sk2");

const BOND: f32 = 83.0;

#[derive(Default, Clone)]
struct Out(Vec<u8>);

impl Out {
    fn u8(mut self, v: u8) -> Out {
        self.0.push(v);
        self
    }
    fn i16(self, v: i16) -> Out {
        self.raw(&v.to_le_bytes())
    }
    fn i32(self, v: i32) -> Out {
        self.raw(&v.to_le_bytes())
    }
    fn f32(self, v: f32) -> Out {
        self.raw(&v.to_le_bytes())
    }
    fn at(self, (x, y): (f32, f32)) -> Out {
        self.f32(x * BOND).f32(y * BOND)
    }
    fn raw(mut self, v: &[u8]) -> Out {
        self.0.extend(v);
        self
    }
    fn short(self, v: &[u8]) -> Out {
        self.i16(v.len() as i16).raw(v)
    }
    fn long(self, v: &[u8]) -> Out {
        self.i32(v.len() as i32).raw(v)
    }
    fn counted(self, v: &[u8]) -> Out {
        self.i32(v.len() as i32 + 4).raw(v)
    }
}

fn out() -> Out {
    Out::default()
}

struct A {
    element: i16,
    at: (f32, f32),
    charge: i8,
    isotope: i16,
    label: &'static str,
    inside: Option<Vec<u8>>,
    tie: Option<[u8; 16]>,
}

fn atom(element: i16, x: f32, y: f32) -> A {
    let (charge, isotope, label) = (0, 32766, "");
    A { element, at: (x, y), charge, isotope, label, inside: None, tie: None }
}

impl A {
    fn bytes(&self) -> Vec<u8> {
        let o = out().f32(1.0).u8(if self.tie.is_some() { 0x0c } else { 4 }).i16(0);
        let o = o.i16(self.element).u8(4).u8(self.charge as u8).i16(self.isotope).short(b"");
        let o = o.at(self.at).f32(0.0).u8(0).u8(0).u8(0).u8(0);
        let o = match &self.inside {
            Some(m) => o.u8(1).raw(m),
            None => o.u8(0),
        };
        let o = o.short(self.label.as_bytes());
        let o = if self.label.is_empty() { o } else { o.i16(0).u8(0) };
        let o = o.u8(0);
        self.tie.map_or(o.clone(), |t| o.i16(1).raw(&t)).0
    }
}

fn molecule(atoms: &[A], bonds: &[(i16, i16, u8)], spread: &[(&[i16], i16)]) -> Vec<u8> {
    let way_out = if atoms.iter().any(|a| a.at != (0.0, 0.0)) { -1 } else { 0 };
    molecule_from(atoms, bonds, spread, way_out)
}

/// With the number of the atom that bonds to a label go to.
fn molecule_from(
    atoms: &[A],
    bonds: &[(i16, i16, u8)],
    spread: &[(&[i16], i16)],
    way_out: i16,
) -> Vec<u8> {
    let o = out().u8(0).u8(if spread.is_empty() { 1 } else { 5 }).i16(atoms.len() as i16);
    let o = atoms.iter().fold(o, |o, a| o.short(&a.bytes())).i16(bonds.len() as i16);
    let bond =
        |b: &(i16, i16, u8)| out().f32(1.0).u8(2).i16(0).i16(b.0).i16(b.1).u8(b.2).raw(&[0; 16]).0;
    let o = bonds.iter().fold(o, |o, b| o.short(&bond(b)));
    let o = o.i16(way_out).i16(0);
    let o = o.raw(&[1, 0, 0, 0, 0]);
    if spread.is_empty() {
        return o.0;
    }
    spread
        .iter()
        .fold(o.i16(spread.len() as i16), |o, (bonds, center)| {
            let s = out().raw(&[1, 1, 2]).counted(&[0]).i16(bonds.len() as i16);
            o.counted(&bonds.iter().fold(s, |s, b| s.i16(*b)).i16(*center).0)
        })
        .0
}

/// Points without handles.
fn shape(style: i16, points: &[(f32, f32)], closed: bool) -> Vec<u8> {
    let o = out().u8(1).i16(-1).i16(-1).i16(style).i16(points.len() as i16).u8(closed.into());
    points.iter().fold(o, |o, p| o.u8(1).at(*p)).i16(-1).0
}

const FONT: u8 = 3;
const HEADS: u8 = 4;

fn font(flags: i16, name: &str) -> (u8, Vec<u8>) {
    let o = out().u8(0).i16(24).i16(flags).raw(&[0; 4]).u8(name.len() as u8);
    (FONT, o.raw(name.as_bytes()).i16(300).0)
}

fn heads(codes: [u8; 4], gap: i16) -> (u8, Vec<u8>) {
    (HEADS, out().u8(0).i16(300).raw(&codes).i16(gap).i16(5).i16(5).0)
}

fn file(styles: &[(u8, Vec<u8>)], objects: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let o = out().u8(3).i16(300).i16(styles.len() as i16).i16(objects.len() as i16);
    // One with a long length, the next with a short one.
    let record = |(o, is_long): (Out, bool), (kind, v): &(u8, Vec<u8>)| {
        let is_long = is_long || v.len() > 255 || v.is_empty();
        let o = o.u8(*kind);
        (if is_long { o.u8(0).long(v) } else { o.u8(v.len() as u8).raw(v) }, !is_long)
    };
    let picture = styles.iter().chain(objects).fold((o, true), record).0.i32(0).0;
    let info = out().i16(-1).i16(-1).i16(2480).i16(3508).raw(&[0; 22]).0;
    let page = out().u8(0).u8(0).long(&info).long(&picture).0;
    let document = out().u8(1).i16(1).long(&page).i16(0).0;
    out().short(b"(C) ACD $$").short(b".RPT.( V 2.0 )").long(&document).long(&[0; 8]).0
}

fn read(styles: &[(u8, Vec<u8>)], objects: &[(u8, Vec<u8>)]) -> Struct {
    let d = sk2::read(&file(styles, objects)).unwrap();
    assert!(d.left_out.is_empty(), "{:?}", d.left_out);
    d.doc
}

fn labels(s: &Struct) -> String {
    s.atoms.values().map(|a| a.label.as_str()).collect::<Vec<_>>().join(" ")
}

fn near(a: Vec2, b: Vec2) -> bool {
    a.dist(b) < 1e-3
}

const MOLECULE: u8 = 253;

#[test]
fn atoms_and_bonds() {
    let atoms = [
        atom(5, 1.0, 1.0),
        A { charge: 1, ..atom(6, 2.0, 1.0) },
        A { charge: -1, ..atom(7, 3.0, 1.0) },
        A { isotope: 13, ..atom(5, 1.0, 2.0) },
        atom(16, 2.0, 2.0),
        A { charge: -5, ..atom(24, 3.0, 2.0) },
        A { label: "D", ..atom(-1, 1.0, 3.0) },
        A { label: "R2", ..atom(-1, 2.0, 3.0) },
        A { label: "OTs~", charge: -1, ..atom(-1, 3.0, 3.0) },
    ];
    let bonds = [(0, 1, 2), (1, 2, 4), (0, 3, 5), (1, 4, 7), (2, 5, 6), (3, 6, 3), (4, 7, 1)];
    let s = read(&[], &[(MOLECULE, molecule(&atoms, &bonds, &[]))]);
    assert_eq!(labels(&s), "C N O C Cl Mn H R# OTs");
    let a: Vec<&Atom> = s.atoms.values().collect();
    // ChemSketch made up the charge of the metal.
    assert_eq!(a.iter().map(|a| a.charge).collect::<Vec<_>>(), [0, 1, -1, 0, 0, 0, 0, 0, -1]);
    assert_eq!((a[3].isotope, a[6].isotope, a[7].rglabel), (Some(13), Some(2), Some(2)));
    assert!(near(a[5].pos, v2(3.0, 2.0)), "{:?}", a[5].pos);
    use BondKind::{Dative, Double, Single, Triple};
    use BondStereo::{Down, Either, None, Up};
    let is: Vec<_> = s.bonds.values().map(|b| (b.begin, b.end, b.kind, b.stereo)).collect();
    let wanted = [
        (0, 1, Double, None),
        (1, 2, Single, Up),
        (0, 3, Single, Down),
        (1, 4, Single, Either),
        (2, 5, Dative, None),
        (3, 6, Triple, None),
        (4, 7, Single, None),
    ];
    assert_eq!(is, wanted);
}

/// The atoms and bonds of a ring of six, or of a chain.
fn six() -> (Vec<A>, Vec<(i16, i16, u8)>) {
    let ring = |i: i16| {
        let (y, x) = (f32::from(i) * std::f32::consts::FRAC_PI_3).sin_cos();
        atom(5, x + 3.0, y + 3.0)
    };
    ((0..6).map(ring).collect(), (0..6).map(|i| (i, (i + 1) % 6, 1)).collect())
}

#[test]
fn electrons_that_are_spread() {
    let (mut atoms, bonds) = six();
    atoms.push(atom(-2, 3.0, 3.0));
    // The list has bonds, not atoms, and the point in the middle is no atom.
    let s = read(&[], &[(MOLECULE, molecule(&atoms, &bonds, &[(&[0, 1, 2, 3, 4, 5], 6)]))]);
    assert_eq!(s.atoms.len(), 6);
    assert!(s.bonds.values().all(|b| b.kind == BondKind::Aromatic));

    let (mut atoms, mut bonds) = six();
    atoms.push(A { charge: -1, ..atom(-2, 3.0, 3.0) });
    bonds.pop();
    let s = read(&[], &[(MOLECULE, molecule(&atoms, &bonds, &[(&[0, 1, 2, 3, 4], 6)]))]);
    let kinds: Vec<i32> =
        s.bonds.values().map(|b| if b.kind == BondKind::Double { 2 } else { 1 }).collect();
    assert_eq!(kinds, [2, 1, 2, 1, 2]);
    assert_eq!(s.atoms.values().map(|a| a.charge).sum::<i32>(), -1);
}

#[test]
fn a_metal_over_a_ring() {
    let (mut atoms, mut bonds) = six();
    atoms.extend([atom(-2, 3.0, 3.0), atom(23, 3.0, 5.0)]);
    bonds.push((7, 6, 1));
    let s = read(&[], &[(MOLECULE, molecule(&atoms, &bonds, &[(&[0, 1, 2, 3, 4, 5], 6)]))]);
    assert_eq!((s.atoms.len(), s.bonds.len(), s.haptics.len()), (7, 6, 1));
    assert_eq!(s.attachment_groups.values().next().unwrap().atoms.len(), 6);
}

#[test]
fn a_label_with_a_structure() {
    let inside = [atom(5, 0.0, 0.0), atom(7, 0.0, 0.0), atom(7, 0.0, 0.0)];
    let inside = molecule(&inside, &[(0, 1, 2), (0, 2, 1)], &[]);
    let atoms =
        [atom(5, 1.0, 1.0), A { label: "CO2H", inside: Some(inside), ..atom(-1, 2.0, 1.0) }];
    let s = read(&[], &[(MOLECULE, molecule(&atoms, &[(0, 1, 1)], &[]))]);
    assert_eq!(labels(&s), "C C O O");
    let g = s.sgroups.values().next().unwrap();
    assert_eq!(
        (g.name.as_str(), &g.atoms[..], g.attachment_points[0].atom),
        ("CO2H", &[1, 2, 3][..], 1)
    );
    assert!(g.is_contracted() && near(s.contracted_pos(g), v2(2.0, 1.0)));
    assert!(s.bond_between(0, 1).is_some());
    for b in s.bonds.values().take(2) {
        assert!((s.pos(b.begin).dist(s.pos(b.end)) - 1.0).abs() < 1e-3);
    }
}

fn bracket(kind: u8, corners: [(f32, f32); 4], label: &str) -> Vec<u8> {
    let o = out().u8(3).i16(0).i16(-1).i16(-1).u8(kind).i16(4).u8(1);
    let o = corners.iter().fold(o, |o, p| o.u8(1).at(*p)).f32(17.5).u8(1).raw(&[7; 16]);
    o.i16(0).short(label.as_bytes()).0
}

#[test]
fn a_repeating_unit() {
    let tied = |x| A { tie: Some([7; 16]), ..atom(5, x, 3.0) };
    let atoms = [atom(5, 1.0, 3.0), tied(2.0), tied(3.0), atom(5, 4.0, 3.0)];
    let chain = (MOLECULE, molecule(&atoms, &[(0, 1, 1), (1, 2, 1), (2, 3, 1)], &[]));
    let left = [(1.5, 2.0), (2.0, 2.0), (2.0, 4.0), (1.5, 4.0)];
    let right = [(3.5, 4.0), (3.0, 4.0), (3.0, 2.0), (3.5, 2.0)];
    let pair = |label| [(12, bracket(9, left, "")), (12, bracket(9, right, label)), chain.clone()];
    let s = read(&[], &pair("n"));
    let g = s.sgroups.values().next().unwrap();
    assert_eq!((g.kind.clone(), &g.atoms[..]), (SGroupKind::Sru, &[1, 2][..]));
    assert_eq!((g.subscript.as_str(), g.brackets), ("n", Some(Brackets::Round)));
    assert!(s.shapes.is_empty() && s.brackets_of(g).is_some());
    // Without a number of units they are only lines.
    let s = read(&[], &pair(""));
    assert!(s.sgroups.is_empty() && !s.shapes.is_empty());
}

#[test]
fn arrows_and_lines() {
    let styles = [
        heads([18, 0, 0, 0], 0),
        heads([0, 0, 18, 0], 0),
        heads([18, 0, 18, 0], 0),
        heads([18, 0, 0, 18], 3),
        heads([4, 0, 0, 0], 3),
    ];
    let ends = [(1.0, 1.0), (3.0, 1.0)];
    let objects: Vec<_> = (0..5).map(|i| (1, shape(i, &ends, false))).collect();
    // Like any drawing without bonds, 83 units become 1.
    let s = read(&styles, &objects);
    use ArrowMode::*;
    let is: Vec<_> = s.arrows.values().map(|a| (a.mode.clone(), a.pos[1].x.round())).collect();
    let wanted = [
        (FilledTriangle, 3.0),
        (FilledTriangle, 1.0),
        (BothEndsFilledTriangle, 3.0),
        (EquilibriumFilledTriangle, 3.0),
        (Retrosynthetic, 3.0),
    ];
    assert_eq!(is, wanted);

    // A curve over the line between its ends
    let curve = out().u8(1).i16(-1).i16(-1).i16(0).i16(2).u8(0);
    let curve = curve.u8(3).at((1.0, 3.0)).at((0.0, -4.0 / 3.0));
    let curve = curve.u8(0x81).at((3.0, 3.0)).at((0.0, -4.0 / 3.0)).i16(-1).0;
    let square = [(1.0, 1.0), (2.0, 1.0), (2.0, 2.0), (1.0, 2.0)];
    let s = read(
        &styles,
        &[
            (2, curve),
            (3, shape(-1, &square, true)),
            (5, shape(-1, &square, true)),
            (2, shape(-1, &square, false)),
        ],
    );
    let a = s.arrows.values().next().unwrap();
    assert_eq!(a.mode, ArcFilledTriangle);
    assert!(near(a.pos[0], v2(1.0, 3.0)) && near(a.pos[1], v2(3.0, 3.0)));
    assert!((a.height.unwrap() - 1.0).abs() < 1e-3, "{:?}", a.height);
    let shapes: Vec<ShapeMode> = s.shapes.values().map(|s| s.mode).collect();
    use ShapeMode::*;
    assert_eq!(shapes, [Rectangle, Ellipse, Line, Line, Line]);
}

/// A text of one line, whose runs have the fonts of these numbers.
fn text(at: (f32, f32), runs: &[(i16, &[u8])]) -> Vec<u8> {
    let o = out().u8(0).i16(3).i16(0).i16(1).i16(2).u8(0).at(at).at((at.0 + 0.5, at.1 + 0.5));
    let o = o.raw(&[0; 40]).raw(b"AFT").i32(1).i32(0).i16(1).i32(1).i16(0);
    let o = o.i16(2).i32(runs.len() as i32).raw(&[0; 6]);
    runs.iter().fold(o, |o, (f, t)| o.i16(3).i16(t.len() as i16).i16(0).i16(*f).raw(t)).0
}

#[test]
fn texts() {
    let fonts = [font(0, "Arial"), font(0x0200, "Arial"), font(1, "Symbol")];
    let runs: [(i16, &[u8]); 4] = [(0, b"H"), (1, b"2"), (0, b"O\x85 "), (2, b"D")];
    let objects = [
        (8, text((1.0, 1.0), &runs)),
        (8, text((5.0, 1.0), &[(0, b"+")])),
        (8, text((8.0, 1.0), &[(0, b"+")])),
        // This plus is the charge of an atom.
        (MOLECULE, molecule(&[atom(5, 8.3, 1.3)], &[], &[])),
    ];
    let s = read(&fonts, &objects);
    let t: Vec<&Text> = s.texts.values().collect();
    assert_eq!(t.iter().map(|t| t.plain()).collect::<Vec<_>>(), ["H2O… Δ", "+"]);
    let runs = &t[0].paragraphs[0].runs;
    assert!(runs[1].subscript && !runs[0].subscript && runs[3].bold);
    assert_eq!(runs[0].size, Some(24.0), "12 points, for bonds of 40 pixels");
    assert!(near(t[0].pos, v2(1.0, 1.0)));
    let pluses: Vec<Vec2> = s.pluses.values().copied().collect();
    assert!(pluses.len() == 1 && near(pluses[0], v2(5.25, 1.25)));
}

#[test]
fn what_is_not_known_is_told() {
    let carbon = (MOLECULE, molecule(&[atom(5, 1.0, 1.0)], &[], &[]));
    let group = out().u8(1).i16(1).u8(MOLECULE).u8(0).long(&carbon.1).i16(0).0;
    let objects = [(255, vec![0; 30]), (77, vec![1]), (8, vec![0]), (32, group)];
    let d = sk2::read(&file(&[], &objects)).unwrap();
    assert_eq!(d.doc.atoms.len(), 1);
    assert_eq!(d.left_out.len(), 3, "{:?}", d.left_out);
    assert_eq!(sk2::read(b"no").unwrap_err(), sk2::Sk2Error::NotSk2);
    assert_eq!(sk2::read(b"\x0a\x00(C) ACD $$").unwrap_err(), sk2::Sk2Error::Damaged);
}

#[test]
fn a_real_file() {
    let d = sk2::read(REAL).unwrap();
    assert!(d.left_out.is_empty());
    let s = &d.doc;
    let texts: Vec<String> = s.texts.values().map(Text::plain).collect();
    assert!(texts.iter().any(|t| t.starts_with("C25H47O8")), "{texts:?}");
    assert_eq!(s.components().len(), 3);
    assert!((s.median_bond_length().unwrap() - 1.0).abs() < 1e-6);
    let again = ket::read(&ket::write(s)).unwrap();
    assert_eq!((again.atoms.len(), again.bonds.len()), (s.atoms.len(), s.bonds.len()));
}

/// `DAMAGE_ROUNDS` and `DAMAGE_SEED` are as for the other damaged files.
#[test]
fn damage_does_no_harm() {
    let number =
        |name: &str, or: u64| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let mut state = number("DAMAGE_SEED", 1);
    let mut below = |n: usize| {
        state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (state >> 33) as usize % n.max(1)
    };
    let inside = molecule(&[atom(5, 0.0, 0.0), atom(7, 0.0, 0.0)], &[(0, 1, 2)], &[]);
    let (mut atoms, mut bonds) = six();
    atoms.extend([atom(-2, 3.0, 3.0), atom(23, 3.0, 5.0)]);
    atoms.push(A { label: "Ac", inside: Some(inside), tie: Some([7; 16]), ..atom(-1, 5.0, 3.0) });
    bonds.extend([(7, 6, 1), (0, 8, 1)]);
    let corners = [(1.5, 2.0), (2.0, 2.0), (2.0, 4.0), (1.5, 4.0)];
    let own = file(
        &[font(0, "Symbol"), heads([18, 0, 0, 18], 3)],
        &[
            (MOLECULE, molecule(&atoms, &bonds, &[(&[0, 1, 2, 3, 4, 5], 6)])),
            (12, bracket(8, corners, "n")),
            (8, text((1.0, 1.0), &[(0, b"ab")])),
            (2, shape(1, &[(1.0, 1.0), (2.0, 1.0), (2.0, 5.0)], false)),
        ],
    );
    for file in [&own[..], REAL] {
        for _ in 0..number("DAMAGE_ROUNDS", 4) * 150 {
            let mut bytes = file.to_vec();
            for _ in 0..=below(4) {
                let i = below(bytes.len());
                match below(8) {
                    0 => bytes.truncate(i),
                    1 => drop(bytes.drain(i..(i + 1 + below(8)).min(bytes.len()))),
                    2..=4 => bytes[i] = [0, 1, 2, 0x7f, 0x80, 0xfe, 0xff][below(7)],
                    _ => bytes[i] = below(256) as u8,
                }
                if bytes.is_empty() {
                    break;
                }
            }
            if let Ok(d) = sk2::read(&bytes) {
                svg::export(&d.doc, &Options::default(), 10.0);
                ket::read(&ket::write(&d.doc)).expect("our own KET");
            }
        }
    }
}

#[test]
fn a_label_in_a_label_keeps_its_bond() {
    let ethyl = molecule(&[atom(5, 0.0, 0.0), atom(5, 0.0, 0.0)], &[(0, 1, 1)], &[]);
    let nested = A { label: "Et", inside: Some(ethyl), ..atom(-1, 0.0, 0.0) };
    // The way out is the second atom, the oxygen.
    let inside = molecule_from(&[nested, atom(7, 0.0, 0.0)], &[(0, 1, 1)], &[], 1);
    let outer = A { label: "OEt", inside: Some(inside), ..atom(-1, 1.0, 0.0) };
    let m = molecule(&[atom(5, 0.0, 0.0), outer], &[(0, 1, 1)], &[]);
    let s = read(&[], &[(MOLECULE, m)]);
    let first = s.bonds_of(0);
    let to = s.bonds.get(first[0]).unwrap().other(0);
    assert_eq!(s.atoms.get(to).unwrap().label, "O");
}

#[test]
fn a_large_label_does_not_take_long() {
    let atoms: Vec<A> = (0..800).map(|_| atom(5, 0.0, 0.0)).collect();
    let bonds: Vec<(i16, i16, u8)> = (1..800).map(|i| (i - 1, i, 1)).collect();
    let label = A { label: "X", inside: Some(molecule(&atoms, &bonds, &[])), ..atom(-1, 1.0, 0.0) };
    let start = std::time::Instant::now();
    let s = read(&[], &[(MOLECULE, molecule(&[label], &[], &[]))]);
    assert_eq!(s.atoms.len(), 800);
    assert!(start.elapsed().as_millis() < 500);
}
