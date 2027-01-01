#![allow(unused)]

fn direct(c: bool, a: String, b: String) {
    let r = match c {
        false => &b,
        _ => &a,
    };
    read(r)
}

fn stores(c: bool, mut a: String, mut b: String) {
    let r;
    match c {
        true => r = &a,
        false => r = &b,
    }
    read(r);
}

fn annotated(c: bool, a: String, b: String) {
    let r: &String = match c {
        true => &a,
        _ => &b,
    };
    read(r);
}

fn read(s: &String) {}
