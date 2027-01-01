#![allow(unused)]
fn take(s: String) {}

fn inside(c: bool, n: u8, mut s: String, t: String) {
    if c {
        s = match n {
            0 => s,
            _ => t,
        };
    }
    take(s);
}

fn again(c: bool, n: u8, mut s: String, t: String) {
    s = match n {
        0 => if c { s } else { t },
        _ => s,
    };
}
