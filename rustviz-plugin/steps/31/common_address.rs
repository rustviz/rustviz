#![allow(unused)]

fn give(a: String, c: bool, b: String) {
    let r: &String;
    r = match c {
        true => &a,
        _ => &b,
    };
    show(r);
}

fn show(text: &String) {}
