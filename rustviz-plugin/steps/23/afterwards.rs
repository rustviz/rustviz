#![allow(unused)]
fn take(s: String) {}

fn later(c: bool, d: bool, x: String, y: String, t: String) {
    let mut z = if c { x } else { y };
    if d {
        take(z);
    }
    z = t;
    take(z);
}

fn outer(c: bool, d: bool, x: String, y: String) {
    let z = {
        if c { () }
        if d { x } else { y }
    };
    take(z);
}
