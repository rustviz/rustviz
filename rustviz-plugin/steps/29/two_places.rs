#![allow(unused)]
fn choose(c: bool, a: String, b: String) {
    let r = if c { &a } else { &b };
}

fn later(c: bool, a: String, b: String) {
    let r;
    if c { r = &a; } else { r = &b; }
}

fn change(c: bool, a: String, b: String) {
    let mut r = &a;
    if c { r = &b; }
}

fn once(c: bool, a: String) {
    let r = &a;
    if c {
        r;
    }
}
