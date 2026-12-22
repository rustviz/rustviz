// RustViz turns lints off, so rustc must not report this one as missing.
#![deny(warnings)]

pub fn main() {
    #[expect(unused_mut)]
    let mut name = String::from("Ada");
    println!("{name}");
}
