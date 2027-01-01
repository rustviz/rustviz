#![allow(unused)]
fn take(s: String) {}

fn before(c: bool, mut s: String, t: String) {
    s = if c { s } else { t };
}

fn in_call(c: bool, x: String, y: String) {
    take(if c { x } else { y });
}

fn after(c: bool, mut s: String, t: String) {
    s = if c { t } else { s };
    take(s);
}
