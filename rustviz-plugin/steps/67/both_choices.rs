#![allow(unused)]
fn see(p: &i32) {}

fn varies(c: bool, a: i32, b: i32) {
    let p;
    let q;
    if c {
        p = &a;
        q = &a;
    } else {
        q = &b;
        p = &b;
    }
    see(p);
    see(q);
}

fn certain(c: bool, a: i32, b: i32) {
    let p;
    let q;
    if c {
        p = &a;
        q = &a;
    } else {
        q = &a;
        p = &b;
    }
    see(p);
    see(q);
}

fn last(k: u8, a: i32) {
    let r = &a;
    match k {
        1 => { r; }
        2 => (),
        _ => { r; }
    }
}
