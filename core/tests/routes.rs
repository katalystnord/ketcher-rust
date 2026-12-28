//! Ways of bonds between monomers.

use ketcher_core::geom::{Vec2, v2};
use ketcher_core::model::{Id, Struct};
use ketcher_core::monomers::{Kinds, Monomer};
use serde_json::{Map, Value};

fn monomer(pos: Vec2) -> Monomer {
    Monomer { template: "none".into(), alias: "X".into(), pos, value: Map::new() }
}

/// The same way without the points on its straight parts.
fn corners(way: &[Vec2]) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::new();
    for p in way {
        if out.last().is_some_and(|l| l.dist(*p) < 1e-6) {
            continue;
        }
        while let [.., a, b] = out[..]
            && ((a.x - b.x).abs().max((b.x - p.x).abs()) < 1e-6
                || (a.y - b.y).abs().max((b.y - p.y).abs()) < 1e-6)
        {
            out.pop();
        }
        out.push(*p);
    }
    out
}

/// Layouts with bonds of side chains at random, and where Ketcher's own code
/// (`CanvasMatrix` and `SnakeModePolymerBondRenderer`) turns their corners.
#[test]
fn side_chains_go_the_way_ketcher_sends_them() {
    let text = match std::env::var("ROUTES") {
        Ok(file) => std::fs::read_to_string(file).unwrap(),
        Err(_) => include_str!("data/routes.json").into(),
    };
    let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
    let points = |v: &Value| -> Vec<Vec2> {
        let list = v.as_array().unwrap().iter();
        list.map(|p| v2(p[0].as_f64().unwrap(), p[1].as_f64().unwrap()) * (1.0 / 40.0)).collect()
    };
    for (n, case) in cases.iter().enumerate() {
        let mut s = Struct::default();
        let ids: Vec<Id> =
            points(&case["monomers"]).into_iter().map(|p| s.monomers.add(monomer(p))).collect();
        let bonds = case["bonds"].as_array().unwrap();
        let end = |b: &Value, i: usize| (ids[b["ends"][i].as_u64().unwrap() as usize], "R3");
        let links: Vec<Id> =
            bonds.iter().map(|b| s.add_link(end(b, 0), end(b, 1), false)).collect();
        let routes = s.routes(&Kinds::of(&s), true);
        for (b, link) in bonds.iter().zip(links) {
            let mut theirs = points(&b["corners"]);
            let ours = corners(&routes[&link].way);
            if theirs[0].dist(ours[0]) > 1e-6 {
                theirs.reverse();
            }
            let same = theirs.len() == ours.len()
                && theirs.iter().zip(&ours).all(|(a, b)| a.dist(*b) < 1e-4);
            assert!(same, "case {n}, {b}:\nours {ours:?}\ntheirs {theirs:?}");
        }
    }
}

#[test]
fn a_bond_goes_around_what_is_in_its_way() {
    let mut s = Struct::default();
    let ids: Vec<Id> =
        (0..3).map(|i| s.monomers.add(monomer(v2(1.5 * f64::from(i), 0.0)))).collect();
    let short = s.add_link((ids[0], "R2"), (ids[1], "R1"), false);
    let long = s.add_link((ids[0], "R1"), (ids[2], "R2"), false);
    let kinds = Kinds::of(&s);
    let free = s.routes(&kinds, false);
    assert_eq!(free[&short].way.len(), 2);
    let around = [v2(0.0, 0.0), v2(0.0, -0.75), v2(3.0, -0.75), v2(3.0, 0.0)];
    assert_eq!(free[&long].way, around);
    // In rows it takes the first lane above them.
    let rows = s.routes(&kinds, true);
    assert_eq!(rows[&short].way.len(), 2);
    assert!(rows[&long].way[1].y < -0.45 && !rows[&long].is_side, "{:?}", rows[&long]);
}
