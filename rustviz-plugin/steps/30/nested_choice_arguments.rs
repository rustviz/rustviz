#![allow(unused)]
fn take(s: String) {}
fn keep(s: String) -> String { s }

fn inside(c: bool, d: bool, x: String, y: String, z: String) {
    take(if c {
        keep(if d { x } else { y })
    } else {
        z
    });
}
