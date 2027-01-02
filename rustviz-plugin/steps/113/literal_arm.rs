#![allow(unused)]

fn two(x: &str, y: &str) {}

fn show(i: i32, b: String) {
    let q = b.trim();
    two(match i {
        0 => q,
        1 => q,
        _ => {
            "hi"
        }
    }, q);
}
