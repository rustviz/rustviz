#![allow(unused)]
fn inside(c: bool, a: String, b: String, t: String) {
    let mut s;
    s = if c {
        s = a;
        s
    } else {
        s = b;
        t
    };
}

fn outside(c: bool, mut s: String, a: String, b: String) {
    let old = s;
    s = if c { a } else { b };
}
