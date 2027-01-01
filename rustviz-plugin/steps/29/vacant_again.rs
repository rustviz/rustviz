#![allow(unused)]
fn already_empty(c: bool, mut s: String, t: String, x: String) {
    let old = s;
    s = if c { t } else { x };
}

fn filled_inside(c: bool, t: String, x: String, u: String) {
    let mut s;
    s = if c {
        s = u;
        t
    } else {
        x
    };
}
