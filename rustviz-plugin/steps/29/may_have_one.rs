#![allow(unused)]
fn take(s: String) {}

fn maybe(c: bool, d: bool, x: String, y: String, z: String) {
    let mut s;
    if c {
        s = x;
    }
    s = if d { y } else { z };
    take(s);
}
