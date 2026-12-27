//! Checks against the test files of a Ketcher checkout. Set `KETCHER_DIR` to its
//! path, or keep it next to this repository inside Ketcher-Desktop.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ketcher_core::{ket, mol, topology};
use serde_json::Value;

fn corpus(kind: &str) -> Vec<PathBuf> {
    let root = std::env::var_os("KETCHER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Ketcher-Desktop/ketcher")
        });
    let mut out = Vec::new();
    let mut stack = vec![root.join("ketcher-autotests/tests/test-data").join(kind)];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p)
            } else {
                out.push(p)
            }
        }
    }
    if out.is_empty() {
        eprintln!("no Ketcher checkout found, skipping {kind}");
    }
    out
}

fn count(v: &Value) -> BTreeMap<String, usize> {
    let mut n = BTreeMap::new();
    for node in v["root"]["nodes"].as_array().into_iter().flatten() {
        let def = node["$ref"].as_str().map_or(node, |k| &v[k]);
        let kind = def["type"].as_str().unwrap_or("?");
        if kind == "molecule" || kind == "rgroup" {
            for key in ["atoms", "bonds", "sgroups"] {
                *n.entry(key.into()).or_default() += def[key].as_array().map_or(0, Vec::len);
            }
        } else {
            *n.entry(kind.into()).or_default() += 1;
        }
    }
    // Some files hold connections to molecules that do not exist; those go.
    let exists = |c: &Value| {
        ["endpoint1", "endpoint2"].iter().all(|e| {
            c[e]["moleculeId"]
                .as_str()
                .is_none_or(|m| v.get(m).is_some())
        })
    };
    let all = |key: &str| v["root"][key].as_array().cloned().unwrap_or_default();
    n.insert(
        "connections".into(),
        all("connections").iter().filter(|c| exists(c)).count(),
    );
    n.insert("templates".into(), all("templates").len());
    n.retain(|_, c| *c > 0);
    n
}

#[test]
fn ket_files_survive_a_round_trip() {
    let (mut ok, mut bad) = (0, Vec::new());
    for path in corpus("KET") {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(before) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if before["root"]["nodes"].as_array().is_none() {
            continue;
        }
        let first = ket::read(&text).unwrap();
        let written = ket::write(&first);
        let second = ket::read(&written).unwrap();
        topology::Topology::new(&first, topology::ValenceMode::Default);
        let after: Value = serde_json::from_str(&written).unwrap();
        if count(&before) != count(&after) {
            bad.push(format!(
                "{}: {:?} became {:?}",
                path.display(),
                count(&before),
                count(&after)
            ));
        } else if let Some((a, b)) = ket::write(&second)
            .lines()
            .zip(written.lines())
            .find(|(a, b)| a != b)
        {
            bad.push(format!("{}: {b} became {a}", path.display()));
        } else {
            ok += 1;
        }
    }
    println!("{ok} files kept everything");
    assert!(
        bad.is_empty(),
        "{} files changed:\n{}",
        bad.len(),
        bad[..bad.len().min(25)].join("\n")
    );
}

#[test]
fn molfiles_survive_a_round_trip() {
    let (mut ok, mut engine, mut unreadable, mut bad) = (0, 0, Vec::new(), Vec::new());
    for kind in ["Molfiles-V2000", "Rxn-V2000"] {
        for path in corpus(kind) {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let first = match mol::read(&text) {
                Ok(s) => s,
                Err(mol::MolError::NeedsEngine) => {
                    engine += 1;
                    continue;
                }
                Err(e) => {
                    unreadable.push(format!("{name}: {e}"));
                    continue;
                }
            };
            let rxn = first.is_reaction();
            let write = |s: &_| {
                if rxn {
                    mol::write_rxn(s)
                } else {
                    mol::write(s)
                }
            };
            let written = match write(&first) {
                Ok(w) => w,
                Err(e) => {
                    bad.push(format!("{name}: {e}"));
                    continue;
                }
            };
            let second = mol::read(&written).unwrap_or_else(|e| panic!("{name}: {e}"));
            let size = |s: &ketcher_core::model::Struct| {
                (
                    s.atoms.len(),
                    s.bonds.len(),
                    s.sgroups.len(),
                    s.rgroups.len(),
                )
            };
            if size(&first) != size(&second) {
                bad.push(format!(
                    "{name}: {:?} became {:?}",
                    size(&first),
                    size(&second)
                ));
            } else {
                ok += 1;
            }
        }
    }
    println!(
        "{ok} ok, {engine} left to Indigo, unreadable:\n{}",
        unreadable.join("\n")
    );
    assert!(
        bad.is_empty(),
        "{} files changed:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
