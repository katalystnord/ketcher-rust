//! The real window, driven with clicks and keys but without a screen.

use std::collections::BTreeSet;

use std::io::{Cursor, Write};
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use ketcher::app::{Ketcher, screen_of_atom, screen_of_group, screen_of_monomer};
use ketcher::dialogs::Dialog;
use ketcher::names::{Name, Names};
use ketcher::worker::Purpose;
use ketcher_core::editor::Tool;
use ketcher_core::geom::v2;
use ketcher_core::model::{Arrow, ArrowMode, Atom, Bond, BondKind, BondStereo, Brackets, Id};
use ketcher_core::monomers::{Class, Entry};
use ketcher_core::scene::Item;

type Window = Harness<'static, Ketcher>;

fn window() -> Window {
    let mut h = Harness::builder()
        .with_size(vec2(1200.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .build_eframe(|cc| Ketcher::new(&cc.egui_ctx, None));
    // Pictures would go to the real clipboard.
    h.state_mut().settings.copy_format = 2;
    h.run_steps(3);
    h
}

fn button(h: &mut Window, at: Pos2, pressed: bool) {
    let modifiers = Modifiers::NONE;
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers });
    h.step();
}

fn point(h: &mut Window, at: Pos2) {
    h.event(Event::PointerMoved(at));
    h.step();
}

fn click(h: &mut Window, at: Pos2) {
    point(h, at);
    button(h, at, true);
    // A hand holds the button for some frames, and is never quite still.
    for wobble in [0.0, 1.0, 1.0, 0.0] {
        point(h, at + vec2(wobble, 0.0));
    }
    button(h, at, false);
    h.step();
    // Far enough apart not to be a double click.
    h.run_steps(30);
}

fn drag(h: &mut Window, from: Pos2, to: Pos2) {
    point(h, from);
    button(h, from, true);
    for i in 1..=5 {
        point(h, from + (to - from) * (i as f32 / 5.0));
    }
    button(h, to, false);
    h.step();
}

fn type_key(h: &mut Window, text: &str) {
    h.event(Event::Text(text.into()));
    h.step();
}

fn press_button(h: &mut Window, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn run(h: &mut Window, id: &str) {
    let ctx = h.ctx.clone();
    h.state_mut().run(&ctx, id);
    h.run_steps(3);
}

/// Wait for Indigo.
fn wait(h: &mut Window) {
    let start = Instant::now();
    h.step();
    while h.state().worker.is_busy() || h.state().worker.status.is_none() {
        assert!(start.elapsed() < Duration::from_secs(60), "Indigo takes too long");
        std::thread::sleep(Duration::from_millis(5));
        h.step();
    }
    h.run_steps(3);
}

fn atoms(h: &Window) -> Vec<Id> {
    h.state().editor.doc.atoms.ids().collect()
}
fn at(h: &Window, atom: Id) -> Pos2 {
    screen_of_atom(h.state(), atom)
}
fn middle() -> Pos2 {
    Pos2::new(600.0, 400.0)
}

#[test]
fn menus_hold_the_other_tools() {
    let mut h = window();
    press_button(&mut h, "Single Bond (1)");
    assert!(h.query_by_label("Double Bond (2)").is_none());
    // Pressing the button of the tool in hand opens its menu.
    press_button(&mut h, "Single Bond (1)");
    press_button(&mut h, "Double Bond (2)");
    assert_eq!(h.state().active, "bond-double");
    click(&mut h, middle());
    let kinds: Vec<BondKind> = h.state().editor.doc.bonds.values().map(|b| b.kind).collect();
    assert_eq!(kinds, [BondKind::Double]);
}

#[test]
fn bonds_atoms_undo_and_redo() {
    let mut h = window();
    press_button(&mut h, "Single Bond (1)");
    click(&mut h, middle());
    assert_eq!(atoms(&h).len(), 2);
    let end = at(&h, atoms(&h)[1]);
    click(&mut h, end);
    assert_eq!(atoms(&h).len(), 3);
    // A letter over an atom changes that atom and leaves the tool.
    point(&mut h, end);
    type_key(&mut h, "n");
    let doc = &h.state().editor.doc;
    assert_eq!(doc.atoms.values().filter(|a| a.label == "N").count(), 1);
    assert!(matches!(h.state().editor.tool, Tool::Bond { .. }));
    // Anywhere else it takes up the tool.
    point(&mut h, middle() + vec2(250.0, 200.0));
    type_key(&mut h, "o");
    assert_eq!(h.state().active, "atom-O");
    for _ in 0..3 {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.step();
    }
    assert_eq!(atoms(&h).len(), 0);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.step();
    assert_eq!(atoms(&h).len(), 2);
}

#[test]
fn keys_go_through_bonds_in_turn() {
    let mut h = window();
    press_button(&mut h, "Single Bond (1)");
    click(&mut h, middle());
    let ids = atoms(&h);
    let bond = at(&h, ids[0]) + (at(&h, ids[1]) - at(&h, ids[0])) * 0.5;
    point(&mut h, bond);
    let kind = |h: &Window| h.state().editor.doc.bonds.values().next().unwrap().kind;
    type_key(&mut h, "2");
    assert_eq!(kind(&h), BondKind::Double);
    point(&mut h, bond);
    type_key(&mut h, "3");
    assert_eq!(kind(&h), BondKind::Triple);
}

#[test]
fn moves_and_erases_a_selection() {
    let mut h = window();
    press_button(&mut h, "Cyclohexane (T)");
    click(&mut h, middle());
    let first = atoms(&h)[0];
    let before = h.state().editor.doc.pos(first);
    press_button(&mut h, "Rectangle Selection (Esc)");
    drag(&mut h, middle() - vec2(150.0, 150.0), middle() + vec2(150.0, 150.0));
    assert_eq!(h.state().editor.selection.len(), 12);
    let from = at(&h, first);
    drag(&mut h, from, from + vec2(80.0, 0.0));
    let moved = h.state().editor.doc.pos(first) - before;
    assert!((moved.x - 2.0).abs() < 1e-3 && moved.y.abs() < 1e-3, "{moved:?}");
    h.key_press(Key::Delete);
    h.step();
    assert!(h.state().editor.doc.is_empty());
}

#[test]
fn copies_and_pastes() {
    let mut h = window();
    run(&mut h, "template-3");
    click(&mut h, middle());
    run(&mut h, "select-all");
    h.event(Event::Copy);
    h.step();
    let copied = h.output().platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(t) => Some(t.clone()),
        _ => None,
    });
    let text = copied.expect("text on the clipboard");
    assert!(text.contains("V2000"));
    h.event(Event::Paste(text));
    h.step();
    click(&mut h, middle() + vec2(200.0, 100.0));
    assert_eq!(atoms(&h).len(), 10);
    assert!(matches!(h.state().editor.tool, Tool::Select(_)), "back to selecting after a paste");
}

#[test]
fn double_click_edits_an_atom() {
    let mut h = window();
    run(&mut h, "atom-C");
    click(&mut h, middle());
    run(&mut h, "select-rectangle");
    let p = at(&h, atoms(&h)[0]);
    point(&mut h, p);
    for pressed in [true, false, true, false] {
        button(&mut h, p, pressed);
    }
    h.run_steps(2);
    assert!(matches!(h.state().dialog, Some(Dialog::Atom(_))));
    h.get_by_label("Charge").click();
    h.run_steps(2);
    type_key(&mut h, "2+");
    h.run_steps(2);
    press_button(&mut h, "Apply");
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().editor.doc.atoms.values().next().unwrap().charge, 2);
}

#[test]
fn every_button_has_an_icon() {
    for id in ketcher::app::buttons() {
        assert!(ketcher::icons::icon(id).is_some(), "no icon for {id}");
    }
}

/// Every command, and every window that opens, on an empty and a full canvas.
#[test]
fn every_command_runs() {
    let ids = ketcher::app::commands();
    assert!(ids.len() > 80);
    for drawn in [false, true] {
        let mut h = window();
        for id in &ids {
            // These open a window of the system.
            if *id == "copy-image" {
                continue;
            }
            if drawn && h.state().editor.doc.is_empty() {
                h.state_mut().dialog = None;
                run(&mut h, "template-0");
                click(&mut h, middle());
            }
            run(&mut h, id);
            h.run_steps(3);
            h.state_mut().dialog = None;
            h.step();
        }
        wait(&mut h);
    }
}

#[test]
fn a_structure_turned_in_3d_keeps_its_new_shape() {
    let mut h = window();
    run(&mut h, "template-0");
    click(&mut h, middle());
    let before = h.state().editor.doc.bounds().unwrap();
    run(&mut h, "3d");
    h.run_steps(3);
    drag(&mut h, middle(), middle() + vec2(80.0, 0.0));
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let s = &h.state().editor.doc;
    let after = s.bounds().unwrap();
    assert!(after.width() < 0.9 * before.width());
    assert!((after.height() - before.height()).abs() < 1e-6);
    assert!(s.atoms.values().any(|a| a.z.abs() > 0.1));
}

#[test]
fn a_drawing_gets_a_shape_that_turns_on_the_canvas() {
    let mut h = window();
    run(&mut h, "template-2");
    click(&mut h, middle());
    let flat = h.state().editor.doc.clone();
    h.get_by_label("3D Optimization").click();
    h.run_steps(3);
    let shape = h.state().editor.doc.clone();
    assert!(shape.atoms.values().any(|a| a.z.abs() > 0.1));
    assert!(matches!(h.state().editor.tool, Tool::Turn));
    drag(&mut h, middle(), middle() + vec2(80.0, 30.0));
    assert!(h.state().editor.doc != shape);
    run(&mut h, "undo");
    assert!(h.state().editor.doc == shape);
    run(&mut h, "undo");
    assert!(h.state().editor.doc == flat);
    // Cyclohexane is no sugar.
    h.get_by_label("Haworth Projection").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_some());
    assert!(h.state().editor.doc == flat);
    for button in ["Fischer Projection", "Open Chain"] {
        h.state_mut().dialog = None;
        h.run_steps(3);
        h.get_by_label(button).click();
        h.run_steps(3);
        assert!(h.state().dialog.is_some(), "{button}");
        assert!(h.state().editor.doc == flat);
    }
}

#[test]
fn cleaning_up_a_fischer_projection_keeps_its_centers() {
    let mut h = window();
    wait(&mut h);
    if h.state().worker.is_missing() {
        assert!(std::env::var_os("CI").is_none(), "Indigo must be there in CI");
        return;
    }
    h.state_mut().read(b"OC[C@@H](O)[C@@H](O)[C@@H](O)[C@@H](O)C=O", Purpose::Open);
    wait(&mut h);
    run(&mut h, "fischer");
    let wedges = |h: &Window| {
        let bonds = h.state().editor.doc.bonds.values();
        bonds.filter(|b| matches!(b.stereo, BondStereo::Up | BondStereo::Down)).count()
    };
    assert_eq!(wedges(&h), 0);
    let places = |h: &Window| -> Vec<_> {
        h.state().editor.doc.atoms.values().map(|a| (a.pos, a.z)).collect()
    };
    for view in ["fischer", "haworth"] {
        run(&mut h, view);
        let old = places(&h);
        run(&mut h, "clean");
        wait(&mut h);
        let new = places(&h);
        assert_eq!(old.len(), new.len());
        assert!(
            old.iter().zip(&new).all(|(a, b)| a.0.dist(b.0) < 0.01 && (a.1 - b.1).abs() < 0.01)
        );
    }
    // A layout is flat, and says the same with wedges.
    run(&mut h, "fischer");
    run(&mut h, "layout");
    wait(&mut h);
    assert_eq!(wedges(&h), 4);
    run(&mut h, "clean");
    wait(&mut h);
    assert_eq!(wedges(&h), 4);
}

#[test]
fn opens_smiles_and_calculates() {
    let mut h = window();
    wait(&mut h);
    if h.state().worker.is_missing() {
        let why = h.state().worker.status.clone();
        assert!(std::env::var_os("CI").is_none(), "Indigo must be there in CI: {why:?}");
        eprintln!("SKIPPED: {why:?}; run scripts/fetch-engine.py");
        return;
    }
    h.state_mut().read(b"N[C@@H](C)C(=O)O", Purpose::Open);
    wait(&mut h);
    assert_eq!(atoms(&h).len(), 6);
    run(&mut h, "analyse");
    wait(&mut h);
    match &h.state().dialog {
        Some(Dialog::Values { values: Some(v), .. }) => assert_eq!(v.formula, "C3 H7 N O2"),
        _ => panic!("no values"),
    }
    h.state_mut().dialog = None;
    run(&mut h, "cip");
    wait(&mut h);
    let cip: Vec<_> = h.state().editor.doc.atoms.values().filter_map(|a| a.cip.clone()).collect();
    assert_eq!(cip, ["S"]);
    run(&mut h, "check");
    wait(&mut h);
    assert!(matches!(&h.state().dialog, Some(Dialog::Check { results: Some(_), .. })));
    h.state_mut().dialog = None;
    run(&mut h, "save");
    wait(&mut h);
    match &h.state().dialog {
        Some(Dialog::Save(f)) => assert!(matches!(&f.text, Some(Ok(t)) if t.contains("V2000"))),
        _ => panic!("no save window"),
    }
}

fn names(h: &mut Window) -> Vec<Option<Name>> {
    run(h, "analyse");
    wait(h);
    for _ in 0..1000 {
        if let Some(Dialog::Values { names: Names::Done(all), .. }) = &h.state().dialog {
            let all = all.clone();
            h.state_mut().dialog = None;
            return all;
        }
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    panic!("no names");
}

#[test]
fn a_typed_name_becomes_a_structure() {
    let mut h = window();
    wait(&mut h);
    if h.state().worker.is_missing() {
        return;
    }
    run(&mut h, "name");
    let shown = |h: &mut Window| {
        for _ in 0..4 {
            h.run_steps(3);
            wait(h);
        }
        match &h.state().dialog {
            Some(Dialog::Name(form)) => form.is_ready().then(|| form.target().to_string()),
            _ => panic!("no window for names"),
        }
    };
    type_key(&mut h, "xqz");
    assert_eq!(shown(&mut h), None);
    for _ in 0..3 {
        h.key_press(Key::Backspace);
        h.run_steps(2);
    }
    // Hints as it is typed: the first, others with the arrows, Tab to go on.
    type_key(&mut h, "eth");
    assert_eq!(shown(&mut h).as_deref(), Some("ethanol"));
    h.key_press(Key::ArrowDown);
    let second = shown(&mut h).unwrap();
    assert_ne!(second, "ethanol");
    h.key_press(Key::ArrowUp);
    assert_eq!(shown(&mut h).as_deref(), Some("ethanol"));
    h.key_press(Key::Tab);
    h.run_steps(3);
    type_key(&mut h, "amine");
    assert_eq!(shown(&mut h).as_deref(), Some("ethanolamine"));
    h.state_mut().dialog = None;
    h.run_steps(2);
    run(&mut h, "name");
    type_key(&mut h, "aspir");
    assert_eq!(shown(&mut h).as_deref(), Some("aspirin"));
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    click(&mut h, middle());
    assert_eq!(atoms(&h).len(), 13);

    // Pasted names are read as well, and what is neither says so.
    h.state_mut().read(b"(2S)-2-aminopropanoic acid", Purpose::Open);
    wait(&mut h);
    assert_eq!(atoms(&h).len(), 6);
    let named = names(&mut h);
    assert_eq!(named.len(), 1);
    assert_eq!(named[0].as_ref().unwrap().text, "(2S)-2-aminopropanoic acid");
    for (text, atoms_read) in [("aspirin", 13), ("18-crown-6", 18), ("C1CC1", 3)] {
        h.state_mut().read(text.as_bytes(), Purpose::Open);
        wait(&mut h);
        assert_eq!(atoms(&h).len(), atoms_read, "{text}");
    }
    for text in ["18-crown-66", "S18-crown-6", "C1CC"] {
        h.state_mut().read(text.as_bytes(), Purpose::Open);
        wait(&mut h);
        assert!(matches!(h.state().dialog, Some(Dialog::Message { .. })), "{text}");
        h.state_mut().dialog = None;
    }
}

#[test]
fn every_molecule_gets_its_name() {
    let mut h = window();
    wait(&mut h);
    if h.state().worker.is_missing() {
        return;
    }
    let mut named = |text: &str, label: Option<&str>| -> Vec<String> {
        h.state_mut().read(text.as_bytes(), Purpose::Open);
        wait(&mut h);
        if let Some(label) = label {
            for a in h.state_mut().editor.doc.atoms.values_mut() {
                a.stereo_label = a.stereo_label.as_ref().map(|_| label.into());
            }
        }
        let all = names(&mut h).into_iter();
        all.map(|n| n.map_or(String::new(), |n| n.text)).collect()
    };
    assert_eq!(
        named("C=Cc1ccccc1.[Na+].C1CCOC1.[Cl-]", None),
        ["ethenylbenzene", "sodium chloride", "oxolane"]
    );
    assert_eq!(named("C[C@H](O)CC", None), ["(2S)-butan-2-ol"]);
    assert_eq!(named("C[C@H](O)CC", Some("&1")), ["rac-(2S)-butan-2-ol"]);
    assert_eq!(named("C[C@H](O)CC", Some("or1")), ["rel-(2S)-butan-2-ol"]);
    // Its own mirror image.
    let meso = named("C[C@H](O)[C@@H](C)O", Some("&1"));
    assert_eq!(meso, ["(2R,3S)-butane-2,3-diol"]);
    assert_eq!(named("*CC", None), [""]);
}

#[test]
fn a_click_within_one_frame_counts() {
    let mut h = window();
    run(&mut h, "atom-N");
    point(&mut h, middle());
    for pressed in [true, false] {
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        let event = Event::PointerButton { pos: middle(), button, pressed, modifiers };
        h.input_mut().events.push(event);
    }
    h.step();
    h.run_steps(2);
    assert_eq!(atoms(&h).len(), 1);
}

#[test]
fn a_click_charges_an_atom() {
    let mut h = window();
    run(&mut h, "atom-N");
    click(&mut h, middle());
    let p = at(&h, atoms(&h)[0]);
    press_button(&mut h, "Charge Plus (+)");
    click(&mut h, p);
    assert_eq!(h.state().editor.doc.atoms.values().next().unwrap().charge, 1);
}

#[test]
fn writes_formatted_text() {
    let mut h = window();
    run(&mut h, "template-0");
    click(&mut h, middle());
    run(&mut h, "text");
    click(&mut h, middle() - vec2(300.0, -200.0));
    assert!(matches!(h.state().dialog, Some(Dialog::Text { .. })));
    type_key(&mut h, "H");
    h.run_steps(2);
    press_button(&mut h, "Subscript");
    type_key(&mut h, "2");
    h.run_steps(2);
    press_button(&mut h, "Subscript");
    type_key(&mut h, "O");
    h.run_steps(2);
    press_button(&mut h, "Apply");
    let doc = &h.state().editor.doc;
    let text = doc.texts.values().next().expect("a text");
    let runs: Vec<_> =
        text.paragraphs[0].runs.iter().map(|r| (r.text.as_str(), r.subscript)).collect();
    assert_eq!(runs, [("H", false), ("2", true), ("O", false)]);
    assert!(text.size.x > 0.3);
}

#[test]
fn the_extended_table_shows_every_generic_atom() {
    let mut h = window();
    run(&mut h, "extended-table");
    for (label, _) in ketcher_core::generics::GENERICS.iter().flat_map(|g| g.items) {
        assert!(h.query_all_by_label(label).count() > 0, "{label} is missing");
    }
    press_button(&mut h, "ACY");
    click(&mut h, middle());
    assert_eq!(h.state().editor.doc.atoms.values().next().unwrap().label, "ACY");
}

#[test]
fn buttons_above_the_selection_leave_the_canvas_alone() {
    let mut h = window();
    run(&mut h, "template-0");
    click(&mut h, middle());
    run(&mut h, "select-all");
    let before = at(&h, atoms(&h)[0]);
    let button = h.get_by_label("Flip vertically").rect().center();
    click(&mut h, button);
    assert_eq!(h.state().editor.selection.len(), 12, "still selected");
    assert!((at(&h, atoms(&h)[0]) - before).length() > 5.0, "flipped");
    let button = h.get_by_label("Delete selection").rect().center();
    click(&mut h, button);
    assert!(atoms(&h).is_empty());
}

#[test]
fn monomers_are_picked_placed_and_joined() {
    let mut h = window();
    press_button(&mut h, "Mode");
    press_button(&mut h, "Macromolecules mode");
    assert!(h.state().is_macro);
    // Letters are for atoms, which are not drawn here.
    type_key(&mut h, "n");
    assert!(matches!(h.state().editor.tool, Tool::Select(_)));

    let places = [pos2(300.0, 300.0), pos2(400.0, 300.0)];
    for (name, at) in ["1Nal", "Cya"].iter().zip(places) {
        press_button(&mut h, name);
        assert!(matches!(h.state().editor.tool, Tool::Monomer(_)));
        click(&mut h, at);
    }
    let count =
        |h: &Window| (h.state().editor.doc.monomers.len(), h.state().editor.doc.links.len());
    assert_eq!(count(&h), (2, 0));
    run(&mut h, "bond-single");
    drag(&mut h, places[0], places[1]);
    assert_eq!(count(&h), (2, 1));

    // One more at the end of the chain, by a double click.
    let card = h.get_by_label("Abu").rect().center();
    point(&mut h, card);
    for pressed in [true, false, true, false] {
        button(&mut h, card, pressed);
    }
    h.run_steps(3);
    assert_eq!(count(&h), (3, 2));

    // Two that already are bonded.
    run(&mut h, "bond-single");
    drag(&mut h, places[1], places[0]);
    h.run_steps(3);
    assert!(matches!(h.state().dialog, Some(Dialog::Message { .. })));
    h.state_mut().dialog = None;
    run(&mut h, "undo");
    assert_eq!(count(&h), (2, 1));
}

#[test]
fn unclear_bonds_are_asked_about() {
    let mut h = window();
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, true);
    h.run_steps(3);
    press_button(&mut h, "1Nal");
    click(&mut h, pos2(300.0, 300.0));
    h.state_mut().panel.tab = 2;
    h.run_steps(3);
    press_button(&mut h, "Sugars (202)");
    press_button(&mut h, "R");
    click(&mut h, pos2(400.0, 300.0));
    run(&mut h, "bond-single");
    drag(&mut h, pos2(300.0, 300.0), pos2(400.0, 300.0));
    h.run_steps(3);
    assert!(matches!(h.state().dialog, Some(Dialog::Joint { .. })));
    press_button(&mut h, "Connect");
    assert_eq!(h.state().editor.doc.links.len(), 1);
}

/// Every format of polymers goes in and out through the real library.
#[test]
fn sequences_are_read_and_written() {
    use ketcher::files::{OPENS, SAVES};
    let mut h = window();
    let cases = [
        ("Detect automatically", "PEPTIDE1{A.C.[dA]}$$$$V2.0", "HELM", 3),
        ("Detect automatically", ">one\nMKV\n", "FASTA", 3),
        ("Peptide, 1-letter codes", "ACDE", "Sequence (1-letter code)", 4),
        ("Peptide, 3-letter codes", "AlaCysAsp", "Sequence (3-letter code)", 3),
        ("RNA sequence", "ACGU", "Sequence (1-letter code)", 11),
        ("DNA sequence", "ACGT", "IDT", 11),
        ("IDT", "ACGT", "IDT", 11),
        ("BILN", "A-C-D", "BILN", 3),
    ];
    for (from, text, to, monomers) in cases {
        h.state_mut().editor.edit(|s| *s = Default::default());
        match OPENS.iter().find(|o| o.0 == from).unwrap().1 {
            None => h.state_mut().read(text.as_bytes(), Purpose::Open),
            Some(input) => h.state_mut().read_as(text.into(), input, Purpose::Open),
        }
        wait(&mut h);
        if h.state().worker.is_missing() {
            eprintln!("SKIPPED: Indigo is not there");
            return;
        }
        if let Some(Dialog::Message { text, .. }) = &h.state().dialog {
            panic!("{from}: {text}");
        }
        assert_eq!(h.state().editor.doc.monomers.len(), monomers, "{from}");
        let Some(Dialog::Save(mut form)) = Some(Dialog::save()) else { unreachable!() };
        form.format = SAVES.iter().position(|s| s.0 == to).unwrap();
        h.state_mut().dialog = Some(Dialog::Save(form));
        h.run_steps(3);
        wait(&mut h);
        let Some(Dialog::Save(form)) = &h.state().dialog else { panic!("no dialog") };
        let out = form.text.as_ref().unwrap().as_ref().unwrap().clone();
        println!("{from} {text:?} -> {to} {out:?}");
        let letters = |t: &str| t.replace(">one", "").replace([' ', '\n'], "");
        assert!(letters(&out).contains(&letters(text)), "{to}: {out}");
        h.state_mut().dialog = None;
    }
}

#[test]
fn a_new_monomer_can_be_used_in_sequences() {
    let mut h = window();
    h.state_mut().read(b"N[C@@H](CS)C(=O)O", Purpose::Open);
    wait(&mut h);
    if h.state().worker.is_missing() {
        eprintln!("SKIPPED: Indigo is not there");
        return;
    }
    press_button(&mut h, "Create Monomer");
    press_button(&mut h, "Submit");
    let Some(Dialog::Create(form)) = &mut h.state_mut().dialog else { panic!("it went away") };
    form.about.class = Some(ketcher_core::monomers::Class::Peptide);
    (form.about.code, form.about.analog) = ("MyCys".into(), "C".into());
    let part = &form.draft.part;
    let find = |label: &str| {
        let is_double = |id| {
            part.bonds
                .values()
                .any(|b| b.kind == BondKind::Double && (b.begin == id || b.end == id))
        };
        part.atoms.iter().find(|(id, a)| a.label == label && !is_double(*id)).unwrap().0
    };
    for id in [find("N"), find("O")] {
        form.draft.toggle(id);
    }
    h.run_steps(3);
    press_button(&mut h, "Submit");
    assert!(h.state().dialog.is_none());
    assert_eq!((h.state().editor.doc.monomers.len(), atoms(&h).len()), (1, 0));

    let text = "PEPTIDE1{A.[MyCys].C}$$$$V2.0";
    h.state_mut().read(text.as_bytes(), Purpose::Open);
    wait(&mut h);
    assert!(h.state().dialog.is_none(), "it is not known to Indigo");
    assert_eq!(h.state().editor.doc.monomers.len(), 3);
    let Dialog::Save(mut form) = Dialog::save() else { unreachable!() };
    form.format = ketcher::files::SAVES.iter().position(|s| s.0 == "HELM").unwrap();
    h.state_mut().dialog = Some(Dialog::Save(form));
    h.run_steps(3);
    wait(&mut h);
    let Some(Dialog::Save(form)) = &h.state().dialog else { panic!("no dialog") };
    assert_eq!(form.text.as_ref().unwrap().as_ref().unwrap(), text);
}

/// Switch to the sequence layout, type into it, and pair it with a strand.
#[test]
fn a_nucleotide_is_marked_and_kept_as_a_preset() {
    let mut h = window();
    h.state_mut().read(b"Nc1ncnc2c1ncn2C1OC(CO)C(OP(=O)(O)O)C1O", Purpose::Open);
    wait(&mut h);
    if h.state().worker.is_missing() {
        eprintln!("SKIPPED: Indigo is not there");
        return;
    }
    run(&mut h, "create-monomer");
    let form = |h: &mut Window, f: &dyn Fn(&mut ketcher::create::CreateForm)| {
        let Some(Dialog::Create(form)) = &mut h.state_mut().dialog else { panic!("no form") };
        f(form);
    };
    form(&mut h, &|form| {
        form.set_kind(6);
        let ids: Vec<Id> = form.draft.part.atoms.ids().collect();
        form.draft.toggle(ids[14]);
        form.draft.toggle(ids[20]);
        form.preset.as_mut().unwrap().nucleotide.name("Mine");
    });
    h.run_steps(3);
    // A part is selected by a box in the picture, or here by what it would hold.
    let parts: [(&str, &[usize]); 3] = [
        ("base", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
        ("sugar", &[10, 11, 12, 13, 14, 15, 16, 21, 22]),
        ("phosphate", &[17, 18, 19, 20]),
    ];
    for (i, (name, atoms)) in parts.into_iter().enumerate() {
        form(&mut h, &|form| {
            let ids: Vec<Id> = form.draft.part.atoms.ids().collect();
            let preset = form.preset.as_mut().unwrap();
            preset.tab = i + 1;
            preset.selected = atoms.iter().map(|a| ids[*a]).collect();
        });
        h.run_steps(3);
        press_button(&mut h, &format!("Mark as {name}"));
        h.run_steps(3);
    }
    press_button(&mut h, "Submit");
    h.run_steps(3);
    let left = match &h.state().dialog {
        Some(Dialog::Create(f)) => {
            f.preset.as_ref().unwrap().nucleotide.problems(&f.draft, &h.state().library)
        }
        _ => Vec::new(),
    };
    assert!(h.state().dialog.is_none(), "{left:?}");
    assert!(h.state().library.has_preset("Mine"));
    let doc = &h.state().editor.doc;
    assert_eq!((doc.atoms.len(), doc.monomers.len(), doc.links.len()), (0, 3, 2));
    wait(&mut h);

    // Indigo knows the new monomers.
    let Dialog::Save(mut form) = Dialog::save() else { unreachable!() };
    form.format = ketcher::files::SAVES.iter().position(|s| s.0 == "HELM").unwrap();
    h.state_mut().dialog = Some(Dialog::Save(form));
    h.run_steps(3);
    wait(&mut h);
    h.run_steps(3);
    let Some(Dialog::Save(form)) = &h.state().dialog else { panic!("no form") };
    let text = &form.text;
    let is_right = |t: &String| t.starts_with("RNA1{") && t.contains("MineB");
    assert!(matches!(text, Some(Ok(t)) if is_right(t)), "{text:?}");
}

#[test]
fn sequences_are_typed_and_paired() {
    let mut h = window();
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, true);
    h.run_steps(3);
    press_button(&mut h, "Sequence layout");
    assert!(h.state().is_sequence());

    for letter in ["a", "c", "g"] {
        type_key(&mut h, letter);
        h.run_steps(2);
    }
    let letters = |h: &Window| {
        let doc = &h.state().editor.doc;
        let kinds = ketcher_core::monomers::Kinds::of(doc);
        doc.sequences(&kinds)
            .iter()
            .map(|c| c.iter().map(|n| n.letter.clone()).collect::<String>())
            .collect::<Vec<_>>()
    };
    assert_eq!(letters(&h), ["ACG"]);

    // Backspace takes the last letter away.
    h.event(Event::Key {
        key: Key::Backspace,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(3);
    assert_eq!(letters(&h), ["AC"]);

    // Enter starts a chain of its own.
    h.event(Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(3);
    type_key(&mut h, "u");
    h.run_steps(3);
    assert_eq!(letters(&h), ["AC", "U"]);

    // Amino acids instead.
    press_button(&mut h, "Peptide");
    type_key(&mut h, "k");
    h.run_steps(3);
    assert_eq!(letters(&h), ["AC", "UK"]);

    // The strand that pairs with the first one.
    run(&mut h, "select-all");
    assert!(h.state().can_antisense());
    h.state_mut().create_antisense(false);
    h.run_steps(3);
    assert!(letters(&h).contains(&"GU".to_string()), "{:?}", letters(&h));
}

#[test]
fn a_preset_can_be_built_and_placed() {
    let mut h = window();
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, true);
    h.state_mut().panel.tab = 2;
    h.run_steps(3);
    press_button(&mut h, "New Preset");
    press_button(&mut h, "R");
    press_button(&mut h, "Base: Not selected");
    press_button(&mut h, "baA");
    assert_eq!(h.state().panel.rna.name, "R(baA)");
    press_button(&mut h, "Add to presets");
    assert!(h.state().library.has_preset("R(baA)"));
    // It is in the library, and goes on the canvas as a sugar and a base.
    press_button(&mut h, "R(baA)");
    click(&mut h, middle());
    assert_eq!(h.state().editor.doc.monomers.len(), 2);
}

/// The properties window asks Indigo and shows what it answers.
#[test]
fn macromolecule_properties_are_shown() {
    let mut h = window();
    wait(&mut h);
    if h.state().worker.is_missing() {
        let why = h.state().worker.status.clone();
        assert!(std::env::var_os("CI").is_none(), "Indigo must be there in CI: {why:?}");
        eprintln!("SKIPPED: {why:?}; run scripts/fetch-engine.py");
        return;
    }
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, true);
    h.state_mut().read(b"PEPTIDE1{A.C.D.E}|RNA1{R(A)P.R(C)P.R(G)}$$$$V2.0", Purpose::Open);
    wait(&mut h);
    press_button(&mut h, "Calculate properties");
    assert!(h.state().measuring.shown);
    // The question waits for the drawing to stand still.
    std::thread::sleep(std::time::Duration::from_millis(450));
    wait(&mut h);

    let chains = h.state().measuring.chains.clone();
    assert_eq!(chains.len(), 2, "{chains:?}");
    let peptide = chains.iter().find(|c| c.has_peptides()).expect("a peptide chain");
    assert!(peptide.pka.is_some() && peptide.extinction.is_some(), "{peptide:?}");
    assert_eq!(peptide.hydrophobicity.len(), 4);
    assert_eq!(
        peptide.peptides,
        [("A".into(), 1), ("C".into(), 1), ("D".into(), 1), ("E".into(), 1)]
    );
    let nucleic = chains.iter().find(|c| c.has_nucleotides()).expect("a nucleic chain");
    assert!(nucleic.mass.is_some_and(|m| m > 900.0), "{nucleic:?}");

    // Closing it stops the asking.
    press_button(&mut h, "Close");
    assert!(!h.state().measuring.shown);
}

/// Settings go to a file with Ketcher's own names, and come back.
#[test]
fn settings_travel_through_a_file() {
    let s = ketcher::settings::Settings {
        bond_length: 42.0,
        hydrogen_labels: 1,
        stereo_labels: 2,
        color_abs: [0x12, 0x34, 0x56],
        reset_to_select: 2,
        valence_mode: 0,
        high_resolution: true,
        mode_3d: 2,
        ..Default::default()
    };
    let text = s.to_file();
    assert!(text.contains("\"bondLength\": 42.0"), "{text}");
    assert!(text.contains("\"showHydrogenLabels\": \"Hetero\""), "{text}");
    assert!(text.contains("\"colorOfAbsoluteCenters\": \"#123456\""), "{text}");
    assert!(text.contains("\"resetToSelect\": false"), "{text}");
    assert!(text.contains("\"imageResolution\": \"600\""), "{text}");

    let mut back = ketcher::settings::Settings::default();
    back.from_file(&text).unwrap();
    assert_eq!(back, s);

    // A file of Ketcher's own, holding only some of the settings.
    let mut part = ketcher::settings::Settings::default();
    let before = part.clone();
    let written = r#"{"bondLength":55,"resetToSelect":"paste","miewTheme":"dark",
        "stereoLabelStyle":"Off","valence-mode":"biovia-2017","smart-layout":false}"#;
    part.from_file(written).unwrap();
    assert_eq!(part.bond_length, 55.0);
    assert_eq!(part.reset_to_select, 1);
    assert_eq!(part.theme_3d, 1);
    assert_eq!(part.stereo_labels, 3);
    assert_eq!(part.valence_mode, 1);
    assert!(!part.smart_layout);
    // Everything it says nothing about is left alone.
    assert_eq!(part.font_size, before.font_size);
    assert_eq!(part.color_or, before.color_or);

    assert!(part.from_file("this is not json").is_err());
}

/// Monomers can be shown as the atoms they are made of, and folded away again.
#[test]
fn monomers_expand_to_atoms_and_fold_back() {
    let mut h = window();
    wait(&mut h);
    if h.state().worker.is_missing() {
        let why = h.state().worker.status.clone();
        assert!(std::env::var_os("CI").is_none(), "Indigo must be there in CI: {why:?}");
        eprintln!("SKIPPED: {why:?}; run scripts/fetch-engine.py");
        return;
    }
    h.state_mut().read(b"PEPTIDE1{A.C.D}$$$$V2.0", Purpose::Open);
    wait(&mut h);
    assert_eq!(h.state().editor.doc.monomers.len(), 3);
    assert!(h.state().editor.doc.expanded_part().is_none());

    run(&mut h, "expand-monomers");
    wait(&mut h);
    let doc = h.state().editor.doc.clone();
    assert_eq!(doc.monomers.len(), 3, "they are still monomers");
    let part = doc.expanded_part().expect("atoms to draw");
    // Alanine (7), cysteine (10) and aspartic acid (11), less the three atoms
    // each peptide bond takes away: an OH from one side and an H from the
    // other. Indigo counts the same 14 for the first two on their own.
    assert_eq!(part.atoms.atoms.len(), 22);
    assert_eq!(part.joined.len(), 2, "both peptide bonds are bonds in there");
    // Every atom belongs to the monomer it came from.
    assert!(part.atoms.atoms.ids().all(|a| part.owner.contains_key(&a)));

    // Running it again folds them away, without asking Indigo.
    run(&mut h, "expand-monomers");
    h.run_steps(3);
    assert!(h.state().editor.doc.expanded_part().is_none());
    h.state_mut().editor.undo();
    assert!(h.state().editor.doc.expanded_part().is_some(), "folding can be undone");
}

/// A structure of your own can be kept in the library and used again.
#[test]
fn a_structure_of_your_own_is_kept_as_a_template() {
    let mut h = window();
    wait(&mut h);
    h.state_mut().read(b"CCO", Purpose::Open);
    wait(&mut h);
    if h.state().editor.doc.atoms.is_empty() {
        eprintln!("SKIPPED: no engine to read with");
        return;
    }
    let was = h.state_mut().libraries.get(0).len();

    let mol = h.state().editor.doc.clone();
    // Placed by its last atom, joined along its last bond.
    let atom = mol.atoms.ids().last();
    let bond = mol.bonds.ids().last();
    h.state_mut().libraries.keep("My ethanol", &mol, atom, bond).unwrap();
    let kept = h.state().libraries.own().to_string();
    assert!(kept.contains("My ethanol"), "{kept}");

    // It is in the first tab of the library, in a group of its own.
    let now = h.state_mut().libraries.get(0);
    assert_eq!(now.len(), was + 1);
    let mine = now.last().unwrap();
    assert_eq!(mine.name, "My ethanol");
    assert_eq!(mine.group, "User Templates");
    assert_eq!(mine.mol.atoms.len(), 3);
    // The atom and bond it is placed by came back with it: the last of each.
    let last_atom = mine.mol.atoms.ids().last();
    let last_bond = mine.mol.bonds.ids().last();
    assert_eq!(mine.atom, last_atom);
    assert_eq!(mine.bond, last_bond);

    // And it comes back from the file it is kept in.
    let mut again = ketcher::dialogs::Libraries::default();
    again.restore(kept);
    assert_eq!(again.get(0).last().unwrap().name, "My ethanol");
}

#[test]
fn a_picture_larger_than_the_graphics_card_takes_is_shown() {
    let mut h = window();
    let most = h.ctx.input(|i| i.max_texture_side);
    let size = [most + 1000, 3];
    let png = ketcher::files::png(size, &vec![200; size[0] * size[1] * 4], 96.0).unwrap();
    let data = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, png);
    let rect = ketcher_core::geom::Rect::centered(ketcher_core::geom::v2(0.0, 0.0), 8.0, 1.0);
    let picture = ketcher_core::model::Image { format: "image/png".into(), rect, data };
    h.state_mut().editor.edit(|s| s.images.add(picture.clone()));
    h.run_steps(5);
    // Only what is shown got smaller.
    assert_eq!(h.state().editor.doc.images.values().next(), Some(&picture));
}

#[test]
fn a_drawing_with_an_atom_far_away_can_be_opened() {
    // Any, hydrogen and aromatic bonds are the dashed ones.
    for kind in [BondKind::Any, BondKind::Hydrogen, BondKind::Aromatic] {
        for far in [1e6, 1e12, 1e300] {
            let mut h = window();
            h.state_mut().editor.edit(|s| {
                let atom = |x| ketcher_core::model::Atom::new("C", ketcher_core::geom::v2(x, 0.0));
                let ends = [0.0, far].map(|x| s.atoms.add(atom(x)));
                s.bonds.add(ketcher_core::model::Bond::new(
                    ends[0],
                    ends[1],
                    kind,
                    BondStereo::None,
                ));
            });
            h.run_steps(5);
        }
    }
}

#[test]
fn a_settings_file_cannot_ask_for_the_impossible() {
    let mut s = ketcher::settings::Settings::default();
    let odd = r##"{"bondLength": 1e300, "fontsz": -5, "rotationStep": 0, "hashSpacing": 0,
        "colorOfAbsoluteCenters": "#a\u00e9a\u00e9"}"##;
    s.from_file(odd).unwrap();
    assert_eq!((s.bond_length, s.font_size), (1000.0, 0.1));
    assert_eq!((s.rotation_step, s.hash_spacing), (1.0, 0.1));
    assert_eq!(s.color_abs, [255, 0, 0]);
    s.bond_length = f64::NAN;
    s.keep_to_limits();
    assert_eq!(s.bond_length, 40.0);
}

fn right_click(h: &mut Window, at: Pos2) {
    let (button, modifiers) = (PointerButton::Secondary, Modifiers::NONE);
    point(h, at);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: at, button, pressed, modifiers });
        h.step();
    }
    h.run_steps(5);
}

#[test]
fn atoms_are_highlighted_from_the_menu() {
    let mut h = window();
    run(&mut h, "atom-N");
    click(&mut h, pos2(500.0, 400.0));
    let id = h.state().editor.doc.atoms.ids().next().unwrap();
    let at = screen_of_atom(h.state(), id);
    right_click(&mut h, at);
    press_button(&mut h, "Highlight \u{23f5}");
    press_button(&mut h, "Green");
    let lights = h.state().editor.doc.highlights.clone();
    assert_eq!(lights.into_iter().collect::<Vec<_>>(), [(Item::Atom(id), [0x8b, 0xc1, 0x52])]);
    run(&mut h, "undo");
    assert!(h.state().editor.doc.highlights.is_empty());
}

/// Select every monomer with its bonds, in macromolecules mode.
fn with_peptides(h: &mut Window, letters: &str, ring: bool) -> Vec<Id> {
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, true);
    let library = h.state().library.clone();
    h.state_mut().editor.edit(|s| {
        for c in letters.chars() {
            let fits = |e: &&Entry| e.alias == c.to_string() && e.kind.class == Class::Peptide;
            s.append(&library.piece(library.entries.iter().find(fits).unwrap()), None);
        }
        let ids: Vec<Id> = s.monomers.ids().collect();
        if ring {
            s.add_link((ids[ids.len() - 1], "R2"), (ids[0], "R1"), false);
        }
    });
    run(h, "select-all");
    h.state().editor.doc.monomers.ids().collect()
}

#[test]
fn a_ring_of_monomers_is_arranged_round() {
    let mut h = window();
    with_peptides(&mut h, "ACDEFG", false);
    assert!(h.get_by_label("Arrange as a Ring (Shift+Alt+C)").accesskit_node().is_disabled());
    h.state_mut().editor.undo();
    with_peptides(&mut h, "ACDEFG", true);
    h.run_steps(2);
    press_button(&mut h, "Arrange as a Ring (Shift+Alt+C)");
    wait(&mut h);
    let doc = &h.state().editor.doc;
    assert_eq!((doc.monomers.len(), doc.links.len()), (6, 6));
    let sum = doc.monomers.values().fold(v2(0.0, 0.0), |a, m| a + m.pos);
    let center = sum * (1.0 / 6.0);
    let far: Vec<f64> = doc.monomers.values().map(|m| (m.pos - center).len()).collect();
    assert!(far.iter().all(|d| (d - far[0]).abs() < 0.01 && *d > 1.0), "{far:?}");
    run(&mut h, "undo");
    assert_eq!(h.state().editor.doc.monomers.len(), 6);
}

#[test]
fn losing_side_chains_to_a_modification_is_asked_about() {
    let mut h = window();
    let ids = with_peptides(&mut h, "KAC", false);
    h.state_mut().editor.edit(|s| s.add_link((ids[0], "R3"), (ids[2], "R3"), false));
    run(&mut h, "select-all");
    let at = screen_of_monomer(h.state(), ids[0]);
    for answer in ["Cancel", "Yes"] {
        right_click(&mut h, at);
        press_button(&mut h, "Modify Amino Acids \u{23f5}");
        press_button(&mut h, "Side chain acetylation");
        assert!(matches!(h.state().dialog, Some(Dialog::Confirm { .. })));
        assert_eq!(h.state().editor.doc.links.len(), 3);
        press_button(&mut h, answer);
    }
    let doc = &h.state().editor.doc;
    assert_eq!(doc.links.len(), 2);
    assert_ne!(doc.monomers.get(ids[0]).unwrap().alias, "K");
}

/// A PowerPoint file with these embedded in it.
fn slides(embedded: &[&[u8]]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let how = zip::write::SimpleFileOptions::default();
    for (i, bytes) in embedded.iter().enumerate() {
        let mut object = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        object.create_stream("/CONTENTS").unwrap().write_all(bytes).unwrap();
        zip.start_file(format!("ppt/embeddings/oleObject{i}.bin"), how).unwrap();
        zip.write_all(object.into_inner().get_ref()).unwrap();
    }
    zip.start_file("ppt/presentation.xml", how).unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn a_structure_is_picked_from_a_powerpoint_file() {
    let engine = ketcher_indigo::Engine::find().unwrap();
    let cdx = |smiles| {
        let (from, to) = (ketcher_indigo::Input::Auto, ketcher_indigo::Format::CdxBase64);
        let ket = engine.open(smiles, from, true, &Vec::new()).unwrap();
        ketcher::files::from_base64(&engine.convert(&ket, from, to, &Vec::new()).unwrap()).unwrap()
    };
    let file = slides(&[&cdx("CCO"), b"something else", &cdx("c1ccccc1")]);
    let mut h = window();
    h.state_mut().open_slides("talk.pptx", &file);
    wait(&mut h);
    assert!(h.query_by_label("Structure 3").is_none());
    press_button(&mut h, "Structure 2");
    wait(&mut h);
    press_button(&mut h, "Open as New Project");
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().editor.doc.atoms.len(), 6);

    h.state_mut().open_slides("talk.pptx", b"not a zip file");
    assert!(matches!(h.state().dialog, Some(Dialog::Message { .. })));
}

#[test]
fn presets_are_copied_changed_and_deleted() {
    let mut h = window();
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, true);
    h.state_mut().panel.tab = 2;
    h.run_steps(3);
    let menu = |h: &mut Window, card: &str, entry: &str| {
        let at = h.get_by_label(card).rect().center();
        right_click(h, at);
        press_button(h, entry);
    };
    menu(&mut h, "A", "Duplicate and Edit...");
    assert_eq!(h.state().panel.rna.name, "A_Copy");
    press_button(&mut h, "Phosphate on the left");
    press_button(&mut h, "Add to presets");
    assert!(h.state().library.has_preset("A_Copy"));

    // The phosphate leads to the sugar now.
    press_button(&mut h, "A_Copy");
    click(&mut h, middle());
    let doc = &h.state().editor.doc;
    let at: Vec<f64> = doc.monomers.values().map(|m| m.pos.x).collect();
    assert!(at.len() == 3 && at[2] < at[0], "{at:?}");

    // Indigo reads the library with the new preset in it.
    h.state_mut().read(b"PEPTIDE1{A.C}$$$$V2.0", Purpose::Open);
    wait(&mut h);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().editor.doc.monomers.len(), 2);

    // Changed, it takes the place of what it was.
    menu(&mut h, "A_Copy", "Edit...");
    press_button(&mut h, "Phosphate on the right");
    press_button(&mut h, "Save");
    let library = &h.state().library;
    let key = "monomerGroupTemplate-A_Copy";
    assert!(!library.preset(key).unwrap().is_left);

    menu(&mut h, "A_Copy", "Delete Preset");
    press_button(&mut h, "Yes");
    assert!(!h.state().library.has_preset("A_Copy"));
    assert!(h.state().library.has_preset("A"));
}

#[test]
fn both_strands_are_edited_and_rebuilt_together() {
    let mut h = window();
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, true);
    h.run_steps(3);
    press_button(&mut h, "Sequence layout");
    for letter in ["a", "c", "g"] {
        type_key(&mut h, letter);
        h.run_steps(2);
    }
    run(&mut h, "select-all");
    h.state_mut().create_antisense(false);
    h.state_mut().editor.selection.clear();
    h.run_steps(3);
    let rows = |h: &Window| {
        let doc = &h.state().editor.doc;
        let blocks = doc.blocks(&ketcher_core::monomers::Kinds::of(doc));
        [0, 1].map(|row| {
            let letters = blocks[0].columns.iter().filter_map(|c| c[row].node());
            letters.map(|n| n.letter.as_str()).collect::<String>()
        })
    };
    assert_eq!(rows(&h), ["ACG", "UGC"]);
    h.state_mut().sequencing.caret = 1;
    type_key(&mut h, "u");
    h.run_steps(3);
    assert_eq!(rows(&h), ["AUCG", "UAGC"]);
    let modifiers = Modifiers::NONE;
    let key = Key::Backspace;
    h.event(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.run_steps(3);
    assert_eq!(rows(&h), ["ACG", "UGC"]);

    // On its own, a strand leaves the other alone.
    press_button(&mut h, "Sync");
    type_key(&mut h, "u");
    h.run_steps(3);
    assert_eq!(rows(&h), ["AUCG", "UGC"]);
    run(&mut h, "undo");
    press_button(&mut h, "Sync");

    // The first letter gets another base, and so does the one below it.
    let doc = &h.state().editor.doc;
    let first = doc.sequences(&ketcher_core::monomers::Kinds::of(doc))[0][0].clone();
    h.state_mut().modify_letters(vec![first]);
    h.run_steps(3);
    press_button(&mut h, "Base: A");
    // The heading above the card says the same.
    let card = egui::accesskit::Role::Button;
    h.get_by_role_and_label(card, "G").scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(card, "G").click();
    h.run_steps(3);
    press_button(&mut h, "Update");
    press_button(&mut h, "Yes");
    assert_eq!(rows(&h), ["GCG", "CGC"]);
    assert!(!h.state().panel.rna.editing);
}

#[test]
fn a_bond_moves_to_other_attachment_points() {
    let mut h = window();
    let ids = with_peptides(&mut h, "CC", false);
    h.state_mut().editor.selection.clear();
    let at = ids.iter().map(|id| screen_of_monomer(h.state(), *id).to_vec2());
    let middle = (at.fold(egui::Vec2::ZERO, |a, b| a + b) / 2.0).to_pos2();
    right_click(&mut h, middle);
    press_button(&mut h, "Edit Attachment Points...");
    assert_eq!(h.query_all_by_label("R3").count(), 2);
    h.query_all_by_label("R3").last().unwrap().click();
    h.run_steps(3);
    press_button(&mut h, "Reconnect");
    let ends = |h: &Window| h.state().editor.doc.links.values().next().unwrap().ends.clone();
    let end = |i: usize, p: &str| ketcher_core::monomers::LinkEnd::Monomer(ids[i], p.into());
    assert_eq!(ends(&h), [end(0, "R2"), end(1, "R3")]);
    run(&mut h, "undo");
    assert_eq!(ends(&h), [end(0, "R2"), end(1, "R1")]);
}

#[test]
fn monomers_on_the_canvas_are_edited() {
    let mut h = window();
    let ids = with_peptides(&mut h, "ACA", false);
    h.state_mut().editor.selection.clear();
    let at = screen_of_monomer(h.state(), ids[0]);
    right_click(&mut h, at);
    press_button(&mut h, "Edit All A (2)...");
    press_button(&mut h, "Yes");
    press_button(&mut h, "Submit");
    let names = |h: &Window| -> Vec<String> {
        h.state().editor.doc.monomers.values().map(|m| m.alias.clone()).collect()
    };
    assert_eq!(names(&h), ["A_Copy", "C", "A_Copy"]);
    assert_eq!(h.state().editor.doc.links.len(), 2);

    // One alone, drawn out in molecules mode.
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, false);
    h.run_steps(3);
    let at = screen_of_monomer(h.state(), ids[1]);
    right_click(&mut h, at);
    press_button(&mut h, "Expand monomer");
    let open = |h: &Window| ids.iter().map(|i| h.state().editor.doc.is_expanded(*i)).collect();
    let now: Vec<bool> = open(&h);
    assert_eq!(now, [false, true, false]);
}

#[test]
fn presets_are_filtered_by_their_phosphate() {
    let mut h = window();
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, true);
    h.state_mut().panel.tab = 2;
    h.run_steps(3);
    let library = h.state().library.clone();
    let sides = |wanted: Option<bool>| {
        let all = library.entries.iter().filter(|e| e.is_preset);
        let side = |e: &Entry| {
            let p = library.preset(&e.key).unwrap();
            p.parts[2].is_some().then_some(p.is_left)
        };
        all.filter(|e| side(e) == wanted).count()
    };
    let (right, none) = (sides(Some(false)), sides(None));
    assert!(right > 0);
    press_button(&mut h, "Filter presets");
    h.get_by_label("3'-phosphate").click();
    h.run_steps(3);
    h.get_by_label(&format!("Presets ({right})"));
    h.get_by_label("No phosphate group").click();
    h.run_steps(3);
    h.get_by_label(&format!("Presets ({})", right + none));
    press_button(&mut h, "Reset all");
    let all = library.entries.iter().filter(|e| e.is_preset).count();
    h.get_by_label(&format!("Presets ({all})"));
}

#[test]
fn the_ruler_sets_how_many_go_in_a_row() {
    let mut h = window();
    with_peptides(&mut h, "ACDEFGHIKLMN", false);
    press_button(&mut h, "Snake layout");
    let rows = |h: &Window| {
        let all = h.state().editor.doc.monomers.values();
        let ys: BTreeSet<i64> = all.map(|m| (m.pos.y * 100.0) as i64).collect();
        ys.len()
    };
    let handle = h.get_by_label("Row length").rect().center();
    // A row less by five monomers.
    let step = 60.0 * h.state().zoom;
    let now = h.state().per_row();
    drag(&mut h, handle, handle - vec2(5.0 * step, 0.0));
    h.run_steps(3);
    assert_eq!(h.state().panel.rows[0], now - 5);
    assert_eq!(rows(&h), 12usize.div_ceil(now - 5));

    // The sequence layout has a length of its own, in tens.
    press_button(&mut h, "Sequence layout");
    h.state_mut().set_row_length(12);
    h.run_steps(3);
    assert_eq!(h.state().panel.rows, [now - 5, 10]);
    let ys: BTreeSet<i64> = h.state().letter_rows();
    assert_eq!(ys.len(), 2);
}

fn press_key(h: &mut Window, key: Key) {
    press_key_with(h, Modifiers::NONE, key);
}

fn press_key_with(h: &mut Window, modifiers: Modifiers, key: Key) {
    h.event(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.run_steps(3);
}

#[test]
fn the_caret_goes_in_the_lower_strand() {
    let mut h = window();
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, true);
    h.run_steps(3);
    press_button(&mut h, "Sequence layout");
    for letter in ["a", "c", "g"] {
        type_key(&mut h, letter);
        h.run_steps(2);
    }
    run(&mut h, "select-all");
    h.state_mut().create_antisense(false);
    h.state_mut().editor.selection.clear();
    h.run_steps(3);
    let rows = |h: &Window| {
        let doc = &h.state().editor.doc;
        let blocks = doc.blocks(&ketcher_core::monomers::Kinds::of(doc));
        let columns = blocks.iter().flat_map(|b| &b.columns);
        let row = |row: usize| {
            let letters = columns.clone().filter_map(|c| c[row].node());
            letters.map(|n| n.letter.as_str()).collect::<String>()
        };
        [row(0), row(1)]
    };
    let strands = |h: &Window| {
        let doc = &h.state().editor.doc;
        doc.sequences(&ketcher_core::monomers::Kinds::of(doc)).len()
    };
    // In sync, what is typed below is for the lower strand.
    h.state_mut().sequencing.caret = 1;
    press_key(&mut h, Key::ArrowDown);
    assert!(h.state().sequencing.below);
    type_key(&mut h, "u");
    h.run_steps(3);
    assert_eq!(rows(&h), ["AACG", "UUGC"]);
    run(&mut h, "undo");

    // Alone, only the lower strand changes.
    press_button(&mut h, "Sync");
    h.state_mut().sequencing.caret = 1;
    type_key(&mut h, "g");
    h.run_steps(3);
    // It is the larger one now, so it goes above, and the caret with it.
    assert_eq!(rows(&h), ["CGGU", "GCA"]);
    assert!(!h.state().sequencing.below);
    press_key(&mut h, Key::Delete);
    assert_eq!(rows(&h), ["ACG", "UGC"]);

    assert!(h.state().sequencing.below);

    // Space breaks the strand the caret is in.
    assert_eq!(strands(&h), 2);
    h.state_mut().sequencing.caret = 1;
    press_key(&mut h, Key::Space);
    assert_eq!(strands(&h), 3);
    run(&mut h, "undo");
    press_key(&mut h, Key::ArrowUp);
    assert!(!h.state().sequencing.below);
}

#[test]
fn selected_letters_become_a_monomer_of_the_library() {
    let mut h = window();
    let ids = with_peptides(&mut h, "ACDEF", false);
    press_button(&mut h, "Sequence layout");
    h.state_mut().editor.selection = [Item::Monomer(ids[1]), Item::Monomer(ids[2])].into();
    h.run_steps(3);
    let card = egui::accesskit::Role::Button;
    h.get_by_role_and_label(card, "Abu").click();
    h.run_steps(3);
    let names = |h: &Window| {
        let doc = &h.state().editor.doc;
        let chain = doc.chains().remove(0);
        chain.iter().map(|m| doc.monomers.get(*m).unwrap().alias.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(&h), ["A", "Abu", "Abu", "E", "F"]);

    // With nothing selected it goes in at the caret.
    h.state_mut().editor.selection.clear();
    h.state_mut().sequencing.caret = 1;
    h.run_steps(3);
    h.get_by_role_and_label(card, "Abu").click();
    h.run_steps(3);
    assert_eq!(names(&h), ["A", "Abu", "Abu", "Abu", "E", "F"]);
}

#[test]
fn attachment_groups_are_made_and_removed_from_the_menu() {
    let mut h = window();
    run(&mut h, "template-0");
    click(&mut h, pos2(500.0, 400.0));
    run(&mut h, "select-all");
    let some = h.state().editor.doc.atoms.ids().next().unwrap();
    let at = screen_of_atom(h.state(), some);
    right_click(&mut h, at);
    press_button(&mut h, "Create Attachment Group");
    h.run_steps(3);
    let groups = |h: &Window| h.state().editor.doc.attachment_groups.len();
    assert_eq!(groups(&h), 1);

    // An atom on its own breaks no ring, two opposite ones do.
    let ids: Vec<Id> = h.state().editor.doc.atoms.ids().collect();
    h.state_mut().editor.selection = [Item::Atom(ids[0]), Item::Atom(ids[3])].into();
    h.state_mut().editor.delete_selection();
    h.run_steps(5);
    press_button(&mut h, "Cancel");
    h.run_steps(3);
    assert_eq!((groups(&h), h.state().editor.doc.atoms.len()), (1, 6));

    run(&mut h, "select-rectangle");
    h.state_mut().editor.selection.clear();
    let group = h.state().editor.doc.attachment_groups.ids().next().unwrap();
    let at = screen_of_group(h.state(), group);
    right_click(&mut h, at);
    press_button(&mut h, "Remove Attachment Group");
    h.run_steps(3);
    assert_eq!((groups(&h), h.state().editor.doc.atoms.len()), (0, 6));
}

#[test]
fn several_monomers_are_made_into_one() {
    let mut h = window();
    let ids = with_peptides(&mut h, "ACD", false);
    h.state_mut().editor.selection = ids[1..].iter().map(|id| Item::Monomer(*id)).collect();
    h.run_steps(2);
    let place = screen_of_monomer(h.state(), ids[1]);
    right_click(&mut h, place);
    press_button(&mut h, "Create Monomer...");
    h.run_steps(3);
    let Some(Dialog::Create(form)) = &mut h.state_mut().dialog else { panic!("no form") };
    assert_eq!(form.draft.points.len(), 1);
    form.about.class = Some(ketcher_core::monomers::Class::Chem);
    form.about.code = "Both".into();
    form.draft.renumber(0, 1);
    h.run_steps(3);
    press_button(&mut h, "Submit");
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    let doc = &h.state().editor.doc;
    assert_eq!((doc.atoms.len(), doc.monomers.len(), doc.links.len()), (0, 2, 1));
    run(&mut h, "undo");
    assert_eq!(h.state().editor.doc.monomers.len(), 3);
}

#[test]
fn query_properties_are_set_from_the_menu() {
    let mut h = window();
    run(&mut h, "atom-N");
    click(&mut h, pos2(500.0, 400.0));
    let id = h.state().editor.doc.atoms.ids().next().unwrap();
    let place = screen_of_atom(h.state(), id);
    let choose = |h: &mut Window, property: &str, value: &str| {
        right_click(h, place);
        press_button(h, "Query Properties \u{23f5}");
        press_button(h, &format!("{property} \u{23f5}"));
        press_button(h, value);
    };
    choose(&mut h, "Ring bond count", "As drawn");
    choose(&mut h, "Chirality", "clockwise");
    let atom = |h: &Window| h.state().editor.doc.atoms.get(id).unwrap().clone();
    assert_eq!(atom(&h).ring_bond_count, -2);
    assert_eq!(atom(&h).query.chirality.as_deref(), Some("clockwise"));
    choose(&mut h, "Chirality", "none");
    assert_eq!(atom(&h).query.chirality, None);
}

#[test]
fn letters_are_selected_with_shift_and_arrows() {
    let mut h = window();
    let ctx = h.ctx.clone();
    h.state_mut().set_macro(&ctx, true);
    h.run_steps(3);
    press_button(&mut h, "Sequence layout");
    for letter in ["a", "c", "g"] {
        type_key(&mut h, letter);
        h.run_steps(2);
    }
    let count = |h: &Window| {
        let chosen = h.state().editor.selection.iter();
        chosen.filter(|i| matches!(i, Item::Monomer(_))).count()
    };
    // The caret is at the end. G has no phosphate after it, C has.
    let mut counts = Vec::new();
    let left = Key::ArrowLeft;
    for key in [left, left, Key::ArrowRight, Key::ArrowRight, left, left, left] {
        press_key_with(&mut h, Modifiers::SHIFT, key);
        counts.push(count(&h));
    }
    assert_eq!(counts, [2, 5, 2, 0, 2, 5, 8]);
    assert_eq!(h.state().sequencing.caret, 0);
    press_key(&mut h, Key::ArrowRight);
    assert_eq!((h.state().sequencing.caret, count(&h)), (1, 0));
}

#[test]
fn a_haptic_bond_of_atoms_gets_another_type() {
    let mut h = window();
    h.state_mut().editor.edit(|s| {
        let mut atom = |label: &str, x| {
            s.atoms.add(ketcher_core::model::Atom::new(label, ketcher_core::geom::v2(x, 0.0)))
        };
        let ends = [atom("Fe", 0.0), atom("C", 1.5)].map(ketcher_core::haptic::HapticEnd::Atom);
        s.add_haptic(ends).unwrap();
    });
    h.run_steps(3);
    let [a, b] = atoms(&h)[..] else { panic!("two atoms") };
    let place = screen_of_atom(h.state(), a).lerp(screen_of_atom(h.state(), b), 0.5);
    right_click(&mut h, place);
    press_button(&mut h, "Bond Type \u{23f5}");
    press_button(&mut h, "Double");
    let doc = &h.state().editor.doc;
    let kinds: Vec<BondKind> = doc.bonds.values().map(|b| b.kind).collect();
    assert_eq!((kinds, doc.haptics.len()), (vec![BondKind::Double], 0));
}

#[test]
fn a_repeating_unit_takes_two_clicks() {
    let mut h = window();
    h.state_mut().read(b"CCOCC", ketcher::worker::Purpose::Open);
    wait(&mut h);
    run(&mut h, "sgroup-round");
    let ids = atoms(&h);
    for pair in [[1, 2], [2, 3]] {
        let [a, b] = pair.map(|i: usize| screen_of_atom(h.state(), ids[i]));
        click(&mut h, a.lerp(b, 0.5));
    }
    let groups = |h: &Window| -> Vec<_> {
        let all = h.state().editor.doc.sgroups.values();
        all.map(|g| (g.atoms.len(), g.brackets, g.subscript.clone())).collect()
    };
    let round = Some(ketcher_core::model::Brackets::Round);
    assert_eq!(groups(&h), [(1, round, "n".to_string())]);
    // Indigo does not know about the shape, but it survives a new layout.
    run(&mut h, "layout");
    wait(&mut h);
    assert_eq!(groups(&h), [(1, round, "n".to_string())]);
    // ChemDraw's format gets it by way of a molfile.
    assert!(ketcher::files::for_engine(&h.state().editor.doc).contains("M  SBT  1   1   1"));
}

#[test]
fn a_polymer_weighs_what_its_chain_does() {
    use ketcher::dialogs::Dialog;
    let mut h = window();
    h.state_mut().read(b"COCCOC", ketcher::worker::Purpose::Open);
    wait(&mut h);
    run(&mut h, "sgroup-round");
    let ids = atoms(&h);
    for pair in [[1, 2], [4, 5]] {
        let [a, b] = pair.map(|i: usize| screen_of_atom(h.state(), ids[i]));
        click(&mut h, a.lerp(b, 0.5));
    }
    run(&mut h, "analyse");
    let Some(Dialog::Chains { chains, .. }) = &h.state().dialog else {
        panic!("no window for polymers");
    };
    let ours = chains[0].0.weight(&[3.0]);
    h.state_mut().dialog = None;
    // Three units drawn out, by Indigo.
    h.state_mut().read(b"COCCOCCOCCOC", ketcher::worker::Purpose::Open);
    wait(&mut h);
    run(&mut h, "analyse");
    wait(&mut h);
    let Some(Dialog::Values { values: Some(v), .. }) = &h.state().dialog else {
        panic!("no values");
    };
    let theirs: f64 = v.weight.parse().unwrap();
    assert!((ours - theirs).abs() < 0.01, "{ours} is not {theirs}");
}

#[test]
fn keys_over_an_atom_grow_rings_and_methyls() {
    let mut h = window();
    press_button(&mut h, "Single Bond (1)");
    click(&mut h, middle());
    let end = at(&h, atoms(&h)[1]);
    point(&mut h, end);
    type_key(&mut h, "t");
    assert_eq!(atoms(&h).len(), 8, "a phenyl hangs on the atom");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.step();
    point(&mut h, end);
    type_key(&mut h, "5");
    assert_eq!(atoms(&h).len(), 7);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.step();
    point(&mut h, end);
    type_key(&mut h, "g");
    assert_eq!(atoms(&h).len(), 4);
    let doc = &h.state().editor.doc;
    let ids = atoms(&h);
    let angle = |a: usize| (doc.pos(ids[a]) - doc.pos(ids[1])).angle();
    let turn = (angle(2) - angle(3)).cos();
    assert!((turn + 0.5).abs() < 1e-6, "isopropyl has 120 degrees between its bonds");
    // The tool stays as it was, and over a bond a ring is fused to it.
    assert!(matches!(h.state().editor.tool, Tool::Bond { .. }));
    let half = at(&h, ids[0]).lerp(at(&h, ids[1]), 0.5);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.step();
    point(&mut h, half);
    type_key(&mut h, "6");
    assert_eq!(atoms(&h).len(), 6);
}

#[test]
fn a_label_is_typed_on_an_atom() {
    let mut h = window();
    press_button(&mut h, "Single Bond (1)");
    click(&mut h, middle());
    let mut typed = |atom: usize, text: &str| {
        let spot = at(&h, atoms(&h)[atom]);
        point(&mut h, spot);
        h.key_press(Key::Enter);
        h.step();
        h.step();
        type_key(&mut h, text);
        h.step();
        h.key_press(Key::Enter);
        h.step();
        h.step();
        assert!(h.state().dialog.is_none(), "{text} is taken");
        h.state().editor.doc.clone()
    };
    let doc = typed(0, "NH3+");
    let n = doc.atoms.values().next().unwrap();
    assert_eq!((n.label.as_str(), n.charge), ("N", 1));
    let doc = typed(1, "boc");
    let names: Vec<&str> = doc.sgroups.values().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["Boc"]);
}

#[test]
fn a_pdf_has_the_size_of_the_drawing() {
    use ketcher::settings::{JOURNAL_STYLES, Settings};
    let mut h = window();
    h.state_mut().read(b"CCO", ketcher::worker::Purpose::Open);
    wait(&mut h);
    let mut widths = Vec::new();
    for style in &JOURNAL_STYLES {
        let mut set = Settings::default();
        set.set_style(style);
        let pdf = ketcher::files::pdf(&h.state().editor.doc, &set.options()).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/FontFile"), "letters stay letters");
        let page = text.split("/MediaBox [").nth(1).unwrap().split(']').next().unwrap();
        widths.push(page.split_whitespace().nth(2).unwrap().parse::<f64>().unwrap());
    }
    // Two bonds of 14.4 points are 25 wide; the rest is letters and margin.
    assert!((25.0..75.0).contains(&widths[0]), "{widths:?}");
    assert!(widths[1] < widths[0] && widths[0] < widths[2], "{widths:?}");
    // Nature's are the smallest of all, and those for slides the largest.
    let of = |name| widths[JOURNAL_STYLES.iter().position(|s| s.name == name).unwrap()];
    assert!(widths.iter().all(|w| of("Nature") <= *w && *w <= of("Slide")), "{widths:?}");
}

#[test]
fn a_file_that_cannot_be_read_does_not_name_the_window() {
    let mut h = window();
    let folder = std::env::temp_dir().join(format!("ketcher-rust-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (good, bad) = (folder.join("good.ket"), folder.join("bad.ket"));
    let ket = ketcher_core::ket::write(&h.state().editor.doc);
    std::fs::write(&good, ket).unwrap();
    std::fs::write(&bad, "{").unwrap();
    h.state_mut().open_path(&good);
    h.state_mut().open_path(&bad);
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(h.state().path.as_ref(), Some(&good));
}

#[test]
fn a_job_that_breaks_does_not_stop_the_next() {
    use ketcher::worker::{Output, Purpose};
    let mut h = window();
    wait(&mut h);
    if h.state().worker.is_missing() {
        return;
    }
    let worker = &mut h.state_mut().worker;
    worker.run(Purpose::Preview, |_| -> ketcher_indigo::Result<Output> { panic!("on purpose") });
    let next =
        worker.run(Purpose::Preview, |e| ketcher_indigo::Result::Ok(Output::Text(e.version())));
    let mut done = Vec::new();
    while done.len() < 2 {
        done.extend(worker.poll());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(done[0].2.is_err());
    assert!(done[1].0 == next && done[1].2.is_ok());
    assert!(!worker.is_busy());
}

#[test]
fn a_bracket_is_dragged_and_its_n_typed_over() {
    let mut h = window();
    run(&mut h, "atom-C");
    click(&mut h, middle());
    let first = atoms(&h)[0];
    h.state_mut().editor.edit(|s| {
        let from = s.pos(first);
        let mut last = first;
        for i in 1..8 {
            let at = from + v2(f64::from(i) * 0.866, f64::from(i % 2) * 0.5);
            let next = s.atoms.add(Atom::new("C", at));
            s.bonds.add(Bond::new(last, next, BondKind::Single, BondStereo::None));
            last = next;
        }
    });
    h.run_steps(3);
    let chain = atoms(&h);
    let on_bond = |h: &Window, i: usize| at(h, chain[i]).lerp(at(h, chain[i + 1]), 0.5);
    run(&mut h, "sgroup-round");
    for i in [1, 3] {
        let p = on_bond(&h, i);
        click(&mut h, p);
    }
    let unit = |h: &Window| {
        let groups: Vec<_> = h.state().editor.doc.sgroups.values().collect();
        assert_eq!(groups.len(), 1);
        (groups[0].atoms.clone(), groups[0].subscript.clone())
    };
    assert_eq!(unit(&h), (chain[2..4].to_vec(), "n".into()));

    // With the select tool, by its middle, and let go well below the chain.
    run(&mut h, "select-rectangle");
    let (from, to) = (on_bond(&h, 3), on_bond(&h, 5) + vec2(0.0, 60.0));
    drag(&mut h, from, to);
    assert_eq!(unit(&h).0, chain[2..6]);

    // The n is by the lower end of the right bracket.
    let length = (at(&h, chain[1]) - at(&h, chain[0])).length();
    let n = on_bond(&h, 5) + vec2(0.25, 0.8) * length;
    click(&mut h, n);
    assert!(matches!(h.state().dialog, Some(Dialog::SGroup(_))));
    type_key(&mut h, "25");
    press_key(&mut h, Key::Enter);
    assert!(h.state().dialog.is_none());
    assert_eq!(unit(&h), (chain[2..6].to_vec(), "25".into()));
}

#[test]
fn the_s_group_button_holds_three_kinds_of_brackets() {
    let mut h = window();
    run(&mut h, "bond-single");
    click(&mut h, middle());
    let key = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
    let first = format!("S-Group [ ]: click two bonds or select atoms ({key}+G)");
    press_button(&mut h, &first);
    press_button(&mut h, &first);
    press_button(&mut h, "S-Group { }: click two bonds or select atoms");
    assert_eq!(h.state().active, "sgroup-curly");
    let p = at(&h, atoms(&h)[0]);
    click(&mut h, p);
    let Some(Dialog::SGroup(form)) = &h.state().dialog else { panic!("no window") };
    assert_eq!(form.brackets(), Some(Brackets::Curly));
}

#[test]
fn keys_walk_along_a_chain_and_repeat_a_label() {
    let mut h = window();
    h.state_mut().read(b"CCCCC", Purpose::Open);
    wait(&mut h);
    let ids = atoms(&h);
    let first = at(&h, ids[0]);
    point(&mut h, first);
    assert_eq!(h.state().editor.hover, Some(Item::Atom(ids[0])));
    press_key(&mut h, Key::ArrowRight);
    press_key(&mut h, Key::ArrowRight);
    assert_eq!(h.state().editor.hover, Some(Item::Atom(ids[2])));
    // Without a label typed before, it is asked for.
    press_key_with(&mut h, Modifiers::SHIFT, Key::Enter);
    assert!(matches!(h.state().dialog, Some(Dialog::Label { .. })));
    type_key(&mut h, "NH2");
    press_key(&mut h, Key::Enter);
    assert!(h.state().dialog.is_none());
    press_key(&mut h, Key::ArrowRight);
    press_key(&mut h, Key::ArrowRight);
    press_key_with(&mut h, Modifiers::SHIFT, Key::Enter);
    assert!(h.state().dialog.is_none());
    let labels: String = h.state().editor.doc.atoms.values().map(|a| a.label.as_str()).collect();
    assert_eq!(labels, "CCNCN");

    // With a selection the same keys move it, by a pixel or by ten.
    let before = h.state().editor.doc.pos(ids[0]);
    h.state_mut().editor.selection = [Item::Atom(ids[0])].into();
    press_key(&mut h, Key::ArrowUp);
    press_key_with(&mut h, Modifiers::SHIFT, Key::ArrowLeft);
    let pixel = 1.0 / h.state().settings.bond_length;
    let moved = h.state().editor.doc.pos(ids[0]) - before;
    assert!(moved.dist(v2(-10.0 * pixel, -pixel)) < 1e-9, "{moved:?}");
}

#[test]
fn a_unit_is_written_out_from_the_menu() {
    let mut h = window();
    h.state_mut().read(b"FCOCl", Purpose::Open);
    wait(&mut h);
    let ids = atoms(&h);
    let unit = [ids[1], ids[2]].into();
    h.state_mut().editor.edit(|s| s.add_unit(&unit, Brackets::Round));
    h.run_steps(3);
    // The n is by the lower end of the right bracket.
    let [o, cl] = [at(&h, ids[2]), at(&h, ids[3])];
    let n = o.lerp(cl, 0.5) + vec2(0.25, 0.8) * (cl - o).length();
    right_click(&mut h, n);
    press_button(&mut h, "Write Out Units...");
    assert!(matches!(h.state().dialog, Some(Dialog::Unroll { count: 3, .. })));
    press_button(&mut h, "Apply");
    let doc = &h.state().editor.doc;
    assert_eq!((doc.atoms.len(), doc.bonds.len(), doc.sgroups.len()), (8, 7, 0));
}

#[test]
fn a_bond_is_set_level_from_the_menu() {
    let mut h = window();
    press_button(&mut h, "Single Bond (1)");
    click(&mut h, middle());
    let ids = atoms(&h);
    let half = at(&h, ids[0]).lerp(at(&h, ids[1]), 0.5);
    right_click(&mut h, half);
    press_button(&mut h, "Turn Molecule \u{23f5}");
    press_button(&mut h, "Bond Upright");
    let doc = &h.state().editor.doc;
    assert!((doc.pos(ids[0]).x - doc.pos(ids[1]).x).abs() < 1e-9);
}

#[test]
fn opens_chemsketch_files() {
    let mut h = window();
    let file = include_bytes!("../../core/tests/data/chemsketch.sk2");
    h.state_mut().read(file, Purpose::Open);
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert!(h.state().editor.doc.atoms.len() > 100);
    h.state_mut().read(&file[..200], Purpose::Open);
    h.run_steps(3);
    assert!(h.query_by_label("This ChemSketch file is damaged.").is_some());
}

#[test]
fn layout_leaves_curved_arrows_where_they_hold_on() {
    let mut h = window();
    wait(&mut h);
    if h.state().worker.is_missing() {
        return;
    }
    let (arc, height) = (ArrowMode::ArcFilledTriangle, Some(1.0));
    h.state_mut().editor.edit(|s| {
        for x in [0.0, 0.7, 4.0, 4.7] {
            s.atoms.add(Atom::new("C", v2(x, x / 3.0)));
        }
        for a in [0, 2] {
            s.bonds.add(Bond::new(a, a + 1, BondKind::Single, BondStereo::None));
        }
        s.arrows.add(Arrow {
            mode: arc.clone(),
            pos: [s.pos(0).lerp(s.pos(1), 0.5), s.pos(2)],
            height,
        });
    });
    h.state_mut().transform(ketcher_indigo::Action::Layout);
    wait(&mut h);
    let s = &h.state().editor.doc;
    let a = s.arrows.values().next().unwrap();
    let ids: Vec<Id> = s.atoms.ids().collect();
    assert!((s.pos(ids[0]).dist(s.pos(ids[1])) - 1.0).abs() < 1e-3, "it was laid out");
    assert_eq!((&a.mode, a.height), (&arc, height));
    assert!(a.pos[0].dist(s.pos(ids[0]).lerp(s.pos(ids[1]), 0.5)) < 1e-3);
    assert!(a.pos[1].dist(s.pos(ids[2])) < 1e-3);
}

#[test]
fn short_bonds_of_a_journal_are_drawn_at_a_size_to_work_with() {
    use ketcher::settings::{JOURNAL_STYLES, Settings};
    let mut h = window();
    let on_screen = |h: &Window| h.state().settings.bond_length * f64::from(h.state().zoom);
    assert_eq!(h.state().zoom, 1.0);
    for style in &JOURNAL_STYLES {
        let mut s = Settings::default();
        s.set_style(style);
        let usual = s.bond_length * f64::from(s.usual_zoom());
        assert!((usual - 40.0).abs() < 0.01, "{}: {usual}", style.name);
        h.state_mut().apply_settings(s);
        assert!((on_screen(&h) - 40.0).abs() < 0.01, "{}", style.name);
    }
    h.state_mut().apply_settings(Settings::default());
    assert!((h.state().zoom - 1.0).abs() < 1e-3);
}
