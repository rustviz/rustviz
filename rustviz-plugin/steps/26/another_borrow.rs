#![allow(unused)]

fn in_use(c: bool, mut x: String) {
    let r = &x;
    if c {
        show(r);
    } else {
        x.push_str("!");
    }
}

fn show(r: &String) {}
