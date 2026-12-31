#![allow(unused)]
fn set(c: bool, mut s: u8, a: u8, b: u8) {
    let r = &s;
    s = if c {
        s = a;
        b
    } else {
        a
    };
}

fn tag(p: Option<String>, mut s: u8) {
    let r = &s;
    let q = r;
    s = if let None = p {
        s + 1
    } else {
        s
    };
}
