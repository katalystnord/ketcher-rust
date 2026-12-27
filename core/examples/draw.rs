//! Draw a KET file: `cargo run --example draw FILE > picture.svg`

fn main() {
    let path = std::env::args().nth(1).expect("a file");
    let text = std::fs::read_to_string(path).expect("a readable file");
    let s = ketcher_core::ket::read(&text).expect("a KET file");
    println!("{}", ketcher_core::svg::export(&s, &Default::default(), 10.0));
}
