#![allow(unused)]
fn pair(a: String, b: String) {}

fn first(c: bool, x: String, y: String, z: String) {
    let mut s = x;
    pair(s, if c {
        s = y;
        s
    } else {
        z
    });
}

fn changed(c: bool, d: bool, mut s: String, t: String, u: String) {
    pair(s, if c {
        s = if d { t } else { u };
        s
    } else {
        t
    });
}
