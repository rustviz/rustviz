#![allow(unused)]

fn lesson(c: bool, mut x: String) {
    let r = &x;
    if c {
        show(r);
    }
    x.push_str("!");
}

fn show(r: &String) {}
