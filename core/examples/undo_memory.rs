//! What undo costs: `cargo run --release --example undo_memory [FILE.ket...]`
//! makes 128 small changes to each drawing and tells how much memory they keep.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use ketcher_core::editor::Editor;
use ketcher_core::geom::{Rect, v2};
use ketcher_core::ket;
use ketcher_core::model::{Atom, Bond, BondKind, BondStereo, Image, Struct};

struct Counting;
static HELD: AtomicUsize = AtomicUsize::new(0);

// SAFETY: passes everything on to the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HELD.fetch_add(layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(p, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

fn chain(atoms: usize) -> Struct {
    let mut s = Struct::default();
    let mut last = None;
    for i in 0..atoms {
        let pos = v2((i % 100) as f64, (i / 100) as f64 * 2.0 + (i % 2) as f64 * 0.5);
        let id = s.atoms.add(Atom::new("C", pos));
        if let Some(l) = last {
            s.bonds.add(Bond::new(l, id, BondKind::Single, BondStereo::None));
        }
        last = Some(id);
    }
    s
}

fn main() {
    let mut picture = chain(30);
    let rect = Rect::centered(v2(0.0, 0.0), 4.0, 3.0);
    let data = "A".repeat(4_000_000);
    picture.images.add(Image { format: "image/png".into(), rect, data });
    let mut all = vec![
        ("30 atoms".to_string(), chain(30)),
        ("300 atoms".to_string(), chain(300)),
        ("3000 atoms".to_string(), chain(3000)),
        ("30 atoms and a 3 MB picture".to_string(), picture),
    ];
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).expect("a readable file");
        let name = path.rsplit('/').next().unwrap_or_default().to_string();
        all.push((name, ket::read(&text).expect("a KET file")));
    }
    println!("{:>10} {:>10} {:>9}  drawing", "drawing", "undo", "a change");
    for (name, s) in all {
        let start = HELD.load(Relaxed);
        let copy = s.clone();
        let one = HELD.load(Relaxed) - start;
        drop(copy);
        let mut editor = Editor::new(Struct::default(), Default::default());
        editor.open(s);
        editor.edit(|s| s.pluses.add(v2(0.0, 0.0)));
        let before = HELD.load(Relaxed);
        let clock = Instant::now();
        for i in 0..127 {
            editor.edit(|s| s.pluses.values_mut().for_each(|p| *p = v2(f64::from(i), 1.0)));
        }
        let time = clock.elapsed().as_secs_f64() * 1000.0 / 127.0;
        let kept = HELD.load(Relaxed) - before;
        println!("{:>7} KB {:>7.1} MB {time:>6.2} ms  {name}", one / 1000, kept as f64 / 1e6);
    }
}
