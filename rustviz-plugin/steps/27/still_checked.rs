#![allow(unused)]

fn constant(mut x: String) {
    let r = &x;
    if false {
        show(r);
    }
    x.push_str("!");
}

fn later(p: Option<String>, mut x: String) {
    let r = &x;
    if let None = p {
        if false {
            show(r);
        }
    }
    x.push_str("!");
}

fn mention() {
    let n: u8;
    match n { _ => () }
}

fn show(s: &String) {}
