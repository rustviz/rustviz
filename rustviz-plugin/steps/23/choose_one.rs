#![allow(unused)]
fn take(s: String) {}

fn choose(c: bool, x: String, y: String) {
    let z = if c {
        x
    } else {
        y
    };
    take(z);
}
