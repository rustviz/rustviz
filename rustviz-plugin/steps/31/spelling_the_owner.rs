#![allow(unused)]

fn read(mut a: String, b: String, c: bool) {
    let r = if c {
        &b
    } else {
        &a
    };
    show(r);
}

fn other(mut a: String, b: String, c: bool) {
    let r: &String;
    r = if c {
        &b
    } else {
        &a
    };
    show(r);
}

fn show(text: &String) {}
