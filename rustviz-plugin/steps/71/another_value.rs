#![allow(unused)]

fn take(s: String) {}
fn show(s: &String) {}

fn borrowed(c: bool, mut s: String, t: String) {
    take(s);
    let r = if c {
        s = String::new();
        &s
    } else {
        &t
    };
    show(r);
}

fn nested(c: bool, d: bool, mut s: String) {
    if c {
        take(s);
        if d {
            s = String::new();
        }
        ()
    }
    ()
}

fn later(c: bool, d: bool, mut s: String) {
    take(s);
    if c {
        s = String::new();
        if d {
            take(s);
        }
    }
    ()
}

fn beside(n: u8, mut s: String) {
    match n {
        0 => { take(s); } 1 => { take(s); s = String::new(); }
        _ => {}
    }
    ()
}
