//! Damaged files must give an error or a drawing, never a crash or a hang.
//!
//! Files that come with the port, and those of a Ketcher checkout when there is
//! one, are damaged at random but always in the same way, then read, drawn and
//! written. `DAMAGE_ROUNDS` says how often each file is damaged, and
//! `DAMAGE_SEED` picks other damage.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ketcher_core::create::Draft;
use ketcher_core::model::{Id, SGroupKind, Struct};
use ketcher_core::monomers::{Kinds, Library};
use ketcher_core::{ket, library, mol, scene::Options, svg};
use serde_json::{Value, json};

/// Far longer than any of these small files needs, even without optimization.
const TOO_LONG: Duration = Duration::from_secs(20);

struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        // SplitMix64: small, and good from any seed.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// A number below `n`, or 0.
    fn below(&mut self, n: usize) -> usize {
        (self.roll() % n.max(1) as u64) as usize
    }
    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
}

// ---- damage ----

fn damage_lines(text: &str, dice: &mut Dice) -> String {
    const FIELDS: [&str; 10] =
        ["  0", " -1", "999", "-99", "   ", "abc", "\u{e9}\u{4e2d}\u{1f600}", "1e9", "NaN", "inf"];
    let mut lines: Vec<String> = text.lines().map(Into::into).collect();
    for _ in 0..=dice.below(3) {
        if lines.is_empty() {
            break;
        }
        let i = dice.below(lines.len());
        match dice.below(8) {
            0 => drop(lines.remove(i)),
            1 => {
                let again = lines[i].clone();
                lines.insert(dice.below(lines.len()), again);
            }
            2 => {
                let other = dice.below(lines.len());
                lines.swap(i, other);
            }
            3 => lines.truncate(i),
            4 => {
                let keep = dice.below(lines[i].chars().count() + 1);
                lines[i] = lines[i].chars().take(keep).collect();
            }
            // A field of three columns, where molfiles have most of theirs.
            _ => {
                let mut chars: Vec<char> = lines[i].chars().collect();
                let at = dice.below(chars.len() + 1);
                let at = if dice.below(4) == 0 { at } else { at / 3 * 3 };
                let end = (at + 3).min(chars.len());
                chars.splice(at..end, dice.pick(&FIELDS).chars());
                lines[i] = chars.into_iter().collect();
            }
        }
    }
    lines.join("\n") + "\n"
}

fn odd_value(dice: &mut Dice) -> Value {
    let odd = [
        json!(null),
        json!(0),
        json!(-1),
        json!(1),
        json!(7),
        json!(255),
        json!(i32::MAX),
        json!(u64::MAX),
        json!(1e300),
        json!(-1e300),
        json!(1e-300),
        json!(""),
        json!("\u{e9}\u{4e2d}\u{1f600}"),
        json!("R99"),
        json!(true),
        json!([]),
        json!({}),
        json!([0, 0]),
    ];
    dice.pick(&odd).clone()
}

/// Every place in a document, as JSON pointers.
fn places(v: &Value, here: &str, out: &mut Vec<String>) {
    let mut go = |key: &str, v: &Value| {
        let there = format!("{here}/{}", key.replace('~', "~0").replace('/', "~1"));
        places(v, &there, out);
        out.push(there);
    };
    match v {
        Value::Array(a) => a.iter().enumerate().for_each(|(i, v)| go(&i.to_string(), v)),
        Value::Object(o) => o.iter().for_each(|(k, v)| go(k, v)),
        _ => {}
    }
}

fn damage_json(text: &str, dice: &mut Dice) -> String {
    let Ok(mut v) = serde_json::from_str::<Value>(text) else {
        return text.into();
    };
    for _ in 0..=dice.below(3) {
        let mut all = Vec::new();
        places(&v, "", &mut all);
        if all.is_empty() {
            break;
        }
        let at = dice.pick(&all).clone();
        let (parent, key) = at.rsplit_once('/').unwrap();
        match dice.below(4) {
            0 => match v.pointer_mut(parent) {
                Some(Value::Array(a)) => drop(a.remove(key.parse().unwrap())),
                Some(Value::Object(o)) => drop(o.remove(key)),
                _ => {}
            },
            1 => {
                let from: &String = dice.pick(&all);
                let other = v.pointer(from).cloned().unwrap_or_default();
                *v.pointer_mut(&at).unwrap() = other;
            }
            2 => {
                if let Some(Value::Array(a)) = v.pointer_mut(parent) {
                    let again = a[key.parse::<usize>().unwrap()].clone();
                    a.push(again);
                }
            }
            _ => *v.pointer_mut(&at).unwrap() = odd_value(dice),
        }
    }
    v.to_string()
}

// ---- what a file goes through ----

fn use_file(text: &str) {
    let is_ket = text.trim_start().starts_with('{');
    let read = if is_ket { ket::read(text).ok() } else { mol::read(text).ok() };
    let Some(mut s) = read else { return };
    use_struct(&s);
    s.rescale();
    svg::export(&s, &Options::default(), 10.0);
    // What is written can be read again.
    ket::read(&ket::write(&s)).expect("our own KET");
    if let Ok(m) = mol::write(&s) {
        let _ = mol::read(&m).map(|s| use_struct(&s));
    }
    if let Ok(m) = mol::write_rxn(&s) {
        let _ = mol::read(&m).map(|s| use_struct(&s));
    }
}

fn use_struct(s: &Struct) {
    svg::export(s, &Options::default(), 10.0);
    let half: BTreeSet<Id> = s.atoms.ids().step_by(2).collect();
    let part = s.subset(&half).0;
    ket::write(&part);
    let _ = mol::write(&part);
    if s.monomers.is_empty() {
        return;
    }
    let kinds = Kinds::of(s);
    s.blocks(&kinds);
    s.places(&kinds);
    let all: BTreeSet<Id> = s.monomers.ids().collect();
    let mut changed = s.clone();
    changed.arrange_in_rows(10);
    changed.add_antisense(&all, false, Library::get());
    changed.blocks(&Kinds::of(&changed));
    all.iter().for_each(|id| changed.set_monomer_expanded(*id, true));
    svg::export(&changed, &Options::default(), 10.0);
    changed.cut_out(&all.into_iter().step_by(2).collect(), Library::get());
    ket::write(&changed);
}

// ---- files ----

/// Files that are always there.
fn own_files() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, sdf) in [
        ("rings", library::RINGS),
        ("groups", library::FUNCTIONAL_GROUPS),
        ("salts", library::SALTS_AND_SOLVENTS),
        ("structures", library::STRUCTURES),
    ] {
        for (i, t) in library::read(sdf).iter().enumerate().step_by(7) {
            out.push((format!("{name} {i} as KET"), ket::write(&t.mol)));
            if let Ok(m) = mol::write(&t.mol) {
                out.push((format!("{name} {i} as molfile"), m));
            }
        }
    }
    let l = Library::get();
    for e in l.entries.iter().step_by(40) {
        let mut s = Struct::default();
        (0..3).for_each(|_| drop(s.append(&l.piece(e), None)));
        out.push((format!("three of {}", e.alias), ket::write(&s)));
    }
    out
}

/// Small files of a Ketcher checkout, found as the corpus tests find them.
fn upstream_files() -> Vec<(String, String)> {
    let root = std::env::var_os("KETCHER_DIR").map(PathBuf::from).unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Ketcher-Desktop/ketcher")
    });
    let data = root.join("ketcher-autotests/tests/test-data");
    let mut stack = ["KET", "Molfiles-V2000", "Rxn-V2000"].map(|k| data.join(k)).to_vec();
    let mut out = Vec::new();
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if e.metadata().is_ok_and(|m| m.len() < 20_000)
                && let Ok(text) = std::fs::read_to_string(&p)
            {
                out.push((p.file_name().unwrap().to_string_lossy().into_owned(), text));
            }
        }
    }
    out.sort();
    out
}

thread_local! {
    /// Where this thread crashed last; `None` in threads that do not catch it.
    static WHERE: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn number(name: &str, or: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or)
}

#[test]
fn damaged_files_neither_crash_nor_hang() {
    let (rounds, seed) = (number("DAMAGE_ROUNDS", 4), number("DAMAGE_SEED", 1));
    let mut files = own_files();
    files.extend(upstream_files());
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if WHERE.with(|w| w.borrow().is_none()) {
            return usual(info);
        }
        let place = info.location().map(ToString::to_string).unwrap_or_default();
        let text = info.payload_as_str().unwrap_or_default().to_string();
        WHERE.with(|w| *w.borrow_mut() = Some(format!("{place}: {text}")));
    }));
    let next = AtomicUsize::new(0);
    // Where it went wrong, with how often and the first file that did it.
    let crashes: Mutex<BTreeMap<String, (usize, String, String)>> = Mutex::default();
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    let busy: Vec<Mutex<Option<(Instant, String, String)>>> =
        (0..threads).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        let workers: Vec<_> = busy
            .iter()
            .map(|busy| {
                let (next, files, crashes) = (&next, &files, &crashes);
                scope.spawn(move || {
                    WHERE.with(|w| *w.borrow_mut() = Some(String::new()));
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some((name, text)) = files.get(i) else { break };
                        for round in 0..rounds {
                            let mut dice = Dice(seed << 48 | (i as u64) << 24 | round);
                            let text = match round {
                                0 => text.clone(),
                                _ if text.trim_start().starts_with('{') => {
                                    damage_json(text, &mut dice)
                                }
                                _ => damage_lines(text, &mut dice),
                            };
                            let name = format!("{name}, round {round}");
                            *busy.lock().unwrap() =
                                Some((Instant::now(), name.clone(), text.clone()));
                            if catch_unwind(AssertUnwindSafe(|| use_file(&text))).is_err() {
                                let place = WHERE.with(|w| w.borrow().clone()).unwrap_or_default();
                                let mut all = crashes.lock().unwrap();
                                all.entry(place).or_insert((0, name, text)).0 += 1;
                            }
                        }
                        *busy.lock().unwrap() = None;
                    }
                })
            })
            .collect();
        while !workers.iter().all(|w| w.is_finished()) {
            std::thread::sleep(Duration::from_millis(50));
            for b in &busy {
                if let Some((since, name, text)) = &*b.lock().unwrap()
                    && since.elapsed() > TOO_LONG
                {
                    // A thread cannot be stopped, so the whole test goes.
                    // Written directly, since the harness only shows what it caught at the end.
                    let _ = writeln!(std::io::stderr(), "this never ends: {name}\n{text}");
                    std::process::exit(1);
                }
            }
        }
    });
    let crashes = crashes.into_inner().unwrap();
    let list = crashes.iter().map(|(place, (n, name, text))| {
        let start: String = text.chars().take(1500).collect();
        format!("{n} times at {place}\nfirst with {name}:\n{start}\n")
    });
    assert!(crashes.is_empty(), "{}", list.collect::<Vec<_>>().join("\n"));
}

// ---- what was found, one by one ----

/// Four carbons in a row, with these property lines.
fn chain(properties: &str) -> String {
    let atoms: String =
        (0..4).map(|x| format!("{x:5}.0000    0.0000    0.0000 C   0  0  0  0  0  0\n")).collect();
    let bonds = "  1  2  1  0\n  2  3  1  0\n  3  4  1  0\n";
    format!("\n\n\n  4  3  0  0  0  0  0  0  0  0999 V2000\n{atoms}{bonds}{properties}M  END\n")
}

/// Two repeats of the first two atoms.
const TWICE: &str = "M  SAL   2  4   1   2   3   4\nM  SPA   2  2   1   2\nM  SMT   2 2\n";

#[test]
fn a_group_over_the_repeats_of_another_can_be_saved() {
    let superatom = "M  STY  2   1 SUP   2 MUL\nM  SAL   1  2   3   4\nM  SMT   1 X\n";
    let s = mol::read(&chain(&format!("{superatom}{TWICE}"))).unwrap();
    // It lay over atoms that were only a repeat, so only the other is left.
    assert_eq!((s.atoms.len(), s.sgroups.len()), (2, 1));
    let again = mol::read(&mol::write(&s).unwrap()).unwrap();
    assert_eq!((again.atoms.len(), again.sgroups.len()), (2, 1));
}

#[test]
fn an_attachment_point_on_a_repeat_moves_to_what_is_repeated() {
    let superatom = "M  STY  2   1 SUP   2 MUL\nM  SAL   1  2   1   3\n\
                     M  SAP   1  1   3   4 1 \nM  SMT   1 X\n";
    let s = mol::read(&chain(&format!("{superatom}{TWICE}"))).unwrap();
    let ids: Vec<Id> = s.atoms.ids().collect();
    let group = s.sgroups.values().find(|g| g.kind == SGroupKind::Superatom).unwrap();
    assert_eq!(group.atoms, [ids[0]]);
    let point = &group.attachment_points[0];
    assert_eq!((point.atom, point.leaving), (ids[0], Some(ids[1])));
    mol::write(&s).unwrap();
}

#[test]
fn billions_of_repeats_are_too_large_for_a_molfile() {
    let many = "M  STY  1   1 MUL\nM  SAL   1  2   1   2\nM  SPA   1  2   1   2\n\
                M  SMT   1 999999999\n";
    let s = mol::read(&chain(many)).unwrap();
    assert_eq!(s.sgroups.values().next().unwrap().mul, Some(999_999_999));
    assert_eq!(mol::write(&s), Err(mol::MolError::TooLarge));
}

#[test]
fn a_reaction_with_fewer_than_no_molecules_is_read() {
    assert!(mol::read("$RXN\n\n\n\n -1 -1\n").unwrap().is_reaction());
}

/// Every kind of line that is drawn in pieces, across a very long way.
#[test]
fn an_atom_far_away_does_not_fill_the_memory() {
    for (kind, stereo) in [(1, 0), (1, 1), (1, 4), (1, 6), (5, 0), (6, 0), (7, 0), (8, 0)] {
        for far in [1e6, 1e12, 1e300] {
            let ket = json!({
                "root": {"nodes": [{"$ref": "mol0"}, {"type": "arrow", "data": {
                    "mode": "dashed-open-angle", "pos": [{"x": 0, "y": 0}, {"x": far, "y": 0}],
                }}]},
                "mol0": {
                    "type": "molecule",
                    "atoms": [
                        {"label": "C", "location": [0, 0, 0], "charge": i32::MIN},
                        {"label": "N", "location": [far, 0, 0], "charge": i32::MAX},
                    ],
                    "bonds": [{"type": kind, "atoms": [0, 1], "stereo": stereo}],
                },
            });
            let s = ket::read(&ket.to_string()).unwrap();
            assert_eq!(s.bonds.len(), 1);
            let picture = svg::export(&s, &Options::default(), 10.0);
            let points = picture.matches(['M', 'L']).count();
            assert!(points < 50_000, "{kind} {stereo} {far}: {points}");
        }
    }
}

/// These are read at every start, so one that crashes would keep the program shut.
#[test]
fn damaged_monomers_and_templates_of_the_user_do_no_harm() {
    let shipped = Library::get();
    let rna = shipped.entries.iter().find(|e| e.is_preset && e.alias == "A").unwrap();
    let mut chain = Struct::default();
    (0..3).for_each(|_| drop(chain.append(&shipped.piece(rna), None)));
    let all: BTreeSet<Id> = chain.monomers.ids().collect();
    // Some take the place of the library's own, the phosphate of RNA included.
    let mut own: serde_json::Map<String, Value> = shipped
        .entries
        .iter()
        .filter(|e| e.alias == "P" || e.key == rna.key)
        .chain(shipped.entries.iter().step_by(150))
        .filter_map(|e| Some((e.key.clone(), shipped.template(&e.key)?.clone())))
        .collect();
    own.insert("root".into(), json!({"type": "monomerTemplate"}));
    let own = Value::Object(own).to_string();
    let sdf: String = library::SALTS_AND_SOLVENTS.chars().take(20_000).collect();
    for round in 0..number("DAMAGE_ROUNDS", 4) * 5 {
        let mut dice = Dice(number("DAMAGE_SEED", 1) << 48 | round);
        let mut l = shipped.clone();
        l.restore(&damage_json(&own, &mut dice));
        l.restore(&l.own());
        l.text();
        for e in &l.entries {
            if l.template(&e.key) != shipped.template(&e.key) {
                use_struct(&l.piece(e));
                l.template(&e.key).and_then(|t| Draft::of_template(&e.key, t));
            }
        }
        let mut s = chain.clone();
        s.add_antisense(&all, round % 2 == 0, &l);
        s.cut_out(&all.iter().copied().skip(3).take(3).collect(), &l);
        for t in library::read(&damage_lines(&sdf, &mut dice)) {
            use_struct(&t.mol);
        }
    }
}
