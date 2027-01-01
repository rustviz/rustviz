#![allow(unused)]
fn back(c: bool, mut s: String) {
    s = if c { s } else { s };
}

fn close(c: bool, mut s: String, t: String, u: String) {
    s = if c {
        let b = u;
        t
    } else {
        s
    };
}

fn replace(n: u8, mut s: String, t: String, u: String) {
    s = match n {
        1 => t,
        _ => u,
    };
}
