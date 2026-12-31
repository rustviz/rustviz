#![allow(unused)]
fn before(c: bool, s: String) {
    if c { let t = s; }
}

fn flip(mut c: bool) {
    let r = &c;
    c = if c {
        false
    } else {
        true
    };
}

fn after(c: bool, s: String) {
    if c { let t = s; }
}
