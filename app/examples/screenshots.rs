//! Pictures of the window with different things open, drawn without a screen.
//!
//!     cargo run -p ketcher --example screenshots -- FOLDER [FILE]

use egui::{Event, Modifiers, PointerButton, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ketcher::app::Ketcher;

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("a folder");
    let file = args.next();
    let views = [
        "",
        "period-table",
        "extended-table",
        "template-lib",
        "settings",
        "save",
        "save-template",
        "analyse",
        "check",
        "atom",
        "sgroup",
        "text",
        "bond",
        "open",
        "name",
        "no-name",
        "values",
        "menu",
        "leaving",
        "context",
        "zoom",
        "3d",
        "shape",
        "haworth",
        "fischer",
        "open-chain",
        "copy",
        "macro",
        "macro-rna",
        "macro-chem",
        "macro-snake",
        "macro-sequence",
        "macro-antisense",
        "macro-double",
        "macro-builder",
        "macro-properties",
        "macro-properties-rna",
        "macro-side",
        "micro-monomers",
        "micro-expanded",
        "create",
        "create-preset",
        "repeat",
        "chains",
        "haptic",
        "journal",
        "held",
    ];
    // Only some of them, if asked.
    let only = std::env::var("VIEWS").unwrap_or_default();
    for view in views {
        if !only.is_empty() && !only.split(',').any(|v| v == view) {
            continue;
        }
        let mut h = Harness::builder()
            .with_size(vec2(1200.0, 800.0))
            .with_step_dt(1.0 / 60.0)
            .wgpu()
            .build_eframe(|cc| Ketcher::new(&cc.egui_ctx, None));
        h.run_steps(3);
        if let Some(f) = &file {
            h.state_mut().open_path(f.as_ref());
        } else {
            h.state_mut().read(b"C[C@H](N)c1ccc(cc1)C(=O)OCC", ketcher::worker::Purpose::Open);
        }
        let settle = |h: &mut Harness<Ketcher>| {
            for _ in 0..400 {
                h.step();
                if !h.state().worker.is_busy() && h.state().worker.status.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            h.run_steps(5);
        };
        settle(&mut h);
        let ctx = h.ctx.clone();
        match view {
            "" => {
                h.state_mut().run(&ctx, "select-all");
            }
            "atom" => {
                let id = h.state().editor.doc.atoms.ids().next().unwrap();
                let p = ketcher::app::screen_of_atom(h.state(), id);
                for pressed in [true, false, true, false] {
                    let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
                    h.event(Event::PointerMoved(p));
                    h.step();
                    h.event(Event::PointerButton { pos: p, button, pressed, modifiers });
                }
            }
            "sgroup" => {
                h.state_mut().run(&ctx, "select-all");
                h.state_mut().run(&ctx, "sgroup");
            }
            "text" => {
                h.state_mut().run(&ctx, "text");
                let p = pos2(300.0, 600.0);
                for pressed in [true, false] {
                    let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
                    h.event(Event::PointerMoved(p));
                    h.step();
                    h.event(Event::PointerButton { pos: p, button, pressed, modifiers });
                }
            }
            "bond" => {
                let ids = h.state().editor.doc.bonds.ids().take(1).collect();
                let request = ketcher_core::editor::Request::Bonds(ids);
                h.state_mut().editor.requests.push(request);
            }
            "open" => {
                let text = "CCO".into();
                h.state_mut().dialog = Some(ketcher::dialogs::Dialog::Open { text, kind: 0 });
            }
            "name" | "no-name" => {
                h.state_mut().run(&ctx, "name");
                h.run_steps(3);
                h.event(Event::Text(
                    if view == "name" { "penicillin G" } else { "penicilin" }.into(),
                ));
                h.run_steps(3);
                settle(&mut h);
            }
            "values" => {
                let text = b"CC1(C)S[C@@H]2[C@H](NC(=O)Cc3ccccc3)C(=O)N2[C@H]1C(=O)O.C1CCOC1.*CC";
                h.state_mut().read(text, ketcher::worker::Purpose::Open);
                settle(&mut h);
                h.state_mut().run(&ctx, "analyse");
                settle(&mut h);
                std::thread::sleep(std::time::Duration::from_millis(300));
                h.run_steps(5);
            }
            "menu" => {
                h.get_by_label("Single Bond (1)").click();
                h.run_steps(3);
                h.get_by_label("Single Bond (1)").click();
            }
            "context" => {
                let id = h.state().editor.doc.atoms.ids().next().unwrap();
                let p = ketcher::app::screen_of_atom(h.state(), id);
                h.event(Event::PointerMoved(p));
                h.step();
                for pressed in [true, false] {
                    let (button, modifiers) = (PointerButton::Secondary, Modifiers::NONE);
                    h.event(Event::PointerButton { pos: p, button, pressed, modifiers });
                    h.step();
                }
            }
            "3d" => {
                h.state_mut().settings.mode_3d = 1;
                let ctx = h.ctx.clone();
                h.state_mut().run(&ctx, "3d");
                if let Some(ketcher::dialogs::Dialog::View3d(v)) = &mut h.state_mut().dialog {
                    v.rotate(0.6, 0.5);
                }
            }
            "shape" => h.state_mut().run(&ctx, "optimize-3d"),
            "haworth" | "fischer" | "open-chain" => h.state_mut().run(&ctx, view),
            "copy" => h.get_by_label("Ways to copy").click(),
            "zoom" => h.get_by_label("Zoom").click(),
            "macro" | "macro-rna" | "macro-chem" => {
                h.state_mut().run(&ctx, "clear");
                let text = b"PEPTIDE1{A.C.D.E.F.G.[dA].K}$$$$V2.0";
                h.state_mut().read(text, ketcher::worker::Purpose::Open);
                h.state_mut().set_macro(&ctx, true);
                h.state_mut().panel.tab = ["macro", "macro-rna", "macro-chem"]
                    .iter()
                    .position(|v| *v == view)
                    .map_or(1, |i| i + 1);
                settle(&mut h);
                if view == "macro" {
                    h.state_mut().run(&ctx, "select-all");
                }
            }
            "create" => {
                h.state_mut().run(&ctx, "clear");
                h.state_mut().read(b"N[C@@H](CS)C(=O)O", ketcher::worker::Purpose::Open);
                settle(&mut h);
                h.state_mut().run(&ctx, "create-monomer");
                if let Some(ketcher::dialogs::Dialog::Create(form)) = &mut h.state_mut().dialog {
                    form.about.class = Some(ketcher_core::monomers::Class::Peptide);
                    form.about.modifications = vec!["N-methylation".into(), "Inversion".into()];
                    for label in ["N", "O", "S"] {
                        let s = form.draft.part.clone();
                        let near =
                            |id| s.bonds.values().filter(move |b| b.begin == id || b.end == id);
                        let fits = |id: &u32| {
                            near(*id).all(|b| b.kind == ketcher_core::model::BondKind::Single)
                        };
                        let mut of = s.atoms.iter().filter(|(_, a)| a.label == label).map(|a| a.0);
                        let id = of.find(fits).unwrap();
                        form.draft.toggle(id);
                    }
                }
            }
            "repeat" | "chains" => {
                use ketcher_core::geom::v2;
                use ketcher_core::model::{Brackets, Struct};
                // Polystyrene, a polyether, PMMA standing up, and a branched one.
                let all = [
                    ("CCC(c1ccccc1)C", [[0, 1], [2, 9]], v2(0.0, 0.0), 0.0, Brackets::Round),
                    (
                        "CCC(c1ccccc1)CC(c1ccccc1)C",
                        [[1, 2], [9, 10]],
                        v2(0.0, 11.0),
                        0.5,
                        Brackets::Round,
                    ),
                    ("COCCO", [[1, 2], [3, 4]], v2(7.0, 0.0), 0.0, Brackets::Square),
                    ("CCC(C)(C(=O)OC)C", [[0, 1], [2, 8]], v2(12.0, 2.0), 1.57, Brackets::Round),
                    (
                        "CNC(=O)CCCCC(=O)NCCCCCCNC",
                        [[0, 1], [17, 18]],
                        v2(5.0, 6.0),
                        0.0,
                        Brackets::Curly,
                    ),
                ];
                let mut doc = Struct::default();
                for (smiles, bonds, at, turn, shape) in all {
                    h.state_mut().run(&ctx, "clear");
                    h.state_mut().read(smiles.as_bytes(), ketcher::worker::Purpose::Open);
                    settle(&mut h);
                    let mut s = h.state().editor.doc.clone();
                    let middle = s.bounds().unwrap().center();
                    for a in s.atoms.values_mut() {
                        a.pos = (a.pos - middle).rotate(turn) + at;
                    }
                    let ids: Vec<u32> = s.atoms.ids().collect();
                    let [a, b] =
                        bonds.map(|[a, b]: [usize; 2]| s.bond_between(ids[a], ids[b]).unwrap());
                    let unit = s.unit_between(a, b);
                    if let Some(unit) = unit {
                        s.add_unit(&unit, shape);
                    }
                    doc.merge(&s);
                }
                let ket = ketcher_core::ket::write(&doc);
                h.state_mut().read(ket.as_bytes(), ketcher::worker::Purpose::Open);
                if view == "chains" {
                    settle(&mut h);
                    h.state_mut().run(&ctx, "analyse");
                }
            }
            "create-preset" => {
                h.state_mut().run(&ctx, "clear");
                let text = b"Nc1ncnc2c1ncn2C1OC(CO)C(OP(=O)(O)O)C1O";
                h.state_mut().read(text, ketcher::worker::Purpose::Open);
                settle(&mut h);
                h.state_mut().run(&ctx, "create-monomer");
                if let Some(ketcher::dialogs::Dialog::Create(form)) = &mut h.state_mut().dialog {
                    form.set_kind(6);
                    let ids: Vec<u32> = form.draft.part.atoms.ids().collect();
                    form.draft.toggle(ids[14]);
                    form.draft.toggle(ids[18]);
                    let preset = form.preset.as_mut().unwrap();
                    preset.nucleotide.name("Mine");
                    let of = |all: &[usize]| all.iter().map(|i| ids[*i]).collect();
                    let sugar = of(&[10, 11, 12, 13, 14, 15, 16, 21, 22]);
                    preset.nucleotide.mark(&form.draft, 0, (0..10).map(|i| ids[i]).collect());
                    preset.nucleotide.mark(&form.draft, 1, sugar);
                    preset.nucleotide.mark(&form.draft, 2, of(&[17, 18, 19, 20]));
                    preset.tab = 3;
                }
            }
            "micro-expanded" => {
                h.state_mut().run(&ctx, "clear");
                let text = b"PEPTIDE1{A.C.D}$$$$V2.0";
                h.state_mut().read(text, ketcher::worker::Purpose::Open);
                settle(&mut h);
                h.state_mut().run(&ctx, "expand-monomers");
                settle(&mut h);
            }
            "haptic" => {
                use ketcher_core::haptic::HapticEnd;
                use ketcher_core::model::Atom;
                h.state_mut().run(&ctx, "clear");
                h.state_mut().read(b"c1ccccc1.c1ccccc1.c1ccccc1", ketcher::worker::Purpose::Open);
                settle(&mut h);
                h.state_mut().editor.edit(|s| {
                    let groups: Vec<_> =
                        s.components().iter().map(|c| s.add_attachment_group(c)).collect();
                    let at = s.group_center(groups[0]).unwrap() + ketcher_core::geom::v2(1.5, 3.0);
                    let cr = HapticEnd::Atom(s.add_atom(Atom::new("Cr", at)));
                    s.add_haptic([cr, HapticEnd::Group(groups[0])]);
                    s.add_haptic([cr, HapticEnd::Group(groups[1])]);
                });
                let s = &h.state().editor.doc;
                let group = s.attachment_groups.ids().next().unwrap();
                h.state_mut().editor.selection = h.state().editor.doc.select_group(group);
                h.run_steps(3);
            }
            "journal" | "held" => {
                use ketcher_core::{editor::Tool, library};
                h.state_mut().run(&ctx, "clear");
                h.state_mut().read(b"Cc1nc(C)nc(C)n1", ketcher::worker::Purpose::Open);
                settle(&mut h);
                let groups = library::read(library::FUNCTIONAL_GROUPS);
                let template = groups.into_iter().find(|t| t.name == "NO2").unwrap();
                let doc = h.state().editor.doc.clone();
                let ends: Vec<u32> =
                    doc.atoms.ids().filter(|a| doc.bonds_of(*a).len() == 1).collect();
                if view == "held" {
                    let at = ketcher::app::screen_of_atom(h.state(), ends[0]);
                    h.state_mut().editor.choose(Tool::Group { template, lone: false });
                    h.event(Event::PointerMoved(at));
                    h.run_steps(60);
                } else {
                    let mut s = ketcher::settings::Settings::default();
                    s.set_style(&ketcher::settings::JOURNAL_STYLES[0]);
                    h.state_mut().apply_settings(s);
                    h.state_mut().editor.edit(|s| {
                        let middle = s.bounds().unwrap().center();
                        for a in ends {
                            let angle = (s.pos(a) - middle).angle();
                            s.stamp_on_atom(&template, a, Some(angle), false);
                        }
                        let all: Vec<u32> = s.sgroups.ids().collect();
                        all.into_iter().for_each(|g| s.set_expanded(g, true));
                    });
                    h.run_steps(3);
                }
            }
            "micro-monomers" => {
                h.state_mut().run(&ctx, "clear");
                let text = b"PEPTIDE1{A.C.D}$$$$V2.0";
                h.state_mut().read(text, ketcher::worker::Purpose::Open);
                settle(&mut h);
            }
            "macro-side" => {
                h.state_mut().run(&ctx, "clear");
                let text = b"PEPTIDE1{A.C.D.E.F.G.H.I.K.L.M.N.P.Q.R.S.T.V.W.Y.A.C.D.E.F.G.H.I.K.L.M.N.P.K.E.C}|\
                    CHEM1{[A6OH]}$PEPTIDE1,CHEM1,2:R3-1:R1|PEPTIDE1,PEPTIDE1,3:R3-29:R3|\
                    PEPTIDE1,PEPTIDE1,4:R3-9:R3|PEPTIDE1,PEPTIDE1,22:R3-36:R3$$$V2.0";
                h.state_mut().read(text, ketcher::worker::Purpose::Open);
                h.state_mut().set_macro(&ctx, true);
                settle(&mut h);
                h.get_by_label("Snake layout").click();
                h.run_steps(3);
            }
            "macro-properties" | "macro-properties-rna" => {
                h.state_mut().run(&ctx, "clear");
                let text = b"PEPTIDE1{A.C.D.E.F.G.H.I.K.L}|RNA1{R(A)P.R(C)P.R(G)P.R(U)}$$$$V2.0";
                h.state_mut().read(text, ketcher::worker::Purpose::Open);
                h.state_mut().set_macro(&ctx, true);
                settle(&mut h);
                h.get_by_label("Calculate properties").click();
                h.run_steps(3);
                // The question waits for the drawing to stand still.
                std::thread::sleep(std::time::Duration::from_millis(450));
                settle(&mut h);
                if view == "macro-properties-rna" {
                    h.get_by_label("RNA/DNA").click();
                    h.run_steps(3);
                }
            }
            "macro-sequence" | "macro-antisense" | "macro-double" => {
                h.state_mut().run(&ctx, "clear");
                let text = b"PEPTIDE1{A.C.D.E.F.G.H.I.K.L.M.N.P.Q.R.S.T.V.W.Y}|RNA1{R(A)P.R(C)P.R(G)P.R(U)P.R(A)P.R(C)P.R(G)P.R(U)P.R(A)}$$$$V2.0";
                h.state_mut().read(text, ketcher::worker::Purpose::Open);
                h.state_mut().set_macro(&ctx, true);
                settle(&mut h);
                if view != "macro-sequence" {
                    h.state_mut().run(&ctx, "select-all");
                    h.state_mut().create_antisense(false);
                    settle(&mut h);
                    h.state_mut().run(&ctx, "deselect");
                }
                let button =
                    if view == "macro-double" { "Snake layout" } else { "Sequence layout" };
                h.get_by_label(button).click();
            }
            "macro-builder" => {
                h.state_mut().run(&ctx, "clear");
                h.state_mut().set_macro(&ctx, true);
                h.state_mut().panel.tab = 2;
                settle(&mut h);
                h.get_by_label("New Preset").click();
                h.run_steps(3);
                // The builder opens with the sugars shown.
                for name in ["R", "Base: Not selected", "baA"] {
                    h.get_by_label(name).click();
                    h.run_steps(3);
                }
            }
            "macro-snake" => {
                h.state_mut().run(&ctx, "clear");
                let text = b"PEPTIDE1{A.C.D.E.F.G.H.I.K.L.M.N.P.Q.R.S.T.V.W.Y}|RNA1{R(A)P.R(C)P.R(G)P.R(U)P.R(A)P.R(C)P.R(G)P.R(U)P.R(A)}$$$$V2.0";
                h.state_mut().read(text, ketcher::worker::Purpose::Open);
                h.state_mut().set_macro(&ctx, true);
                settle(&mut h);
                h.get_by_label("Snake layout").click();
            }
            "leaving" => h.state_mut().leaving = true,
            "save-template" => {
                let name = "Benzoic acid".to_string();
                let mol = h.state().editor.doc.clone();
                let atom = mol.atoms.ids().next();
                let bond = mol.bonds.ids().nth(4);
                h.state_mut().dialog = Some(ketcher::dialogs::Dialog::SaveTemplate {
                    name,
                    atom,
                    bond,
                    trouble: None,
                });
                h.run_steps(3);
            }
            "template-lib" => {
                h.state_mut().run(&ctx, view);
                h.run_steps(3);
                h.get_by_label("L-Amino Acids (20)").click();
            }
            id => h.state_mut().run(&ctx, id),
        }
        settle(&mut h);
        let name = if view.is_empty() { "main" } else { view };
        h.render().expect("a picture").save(format!("{folder}/{name}.png")).expect("saved");
    }
}
