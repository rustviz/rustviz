#![allow(unused)]
fn take(s: String) {}

fn either(c: bool, x: String, y: String) {
    take(if c {
        x
    } else {
        y
    });
}

fn always(c: bool, x: String) {
    take(if c { x } else { x });
}
