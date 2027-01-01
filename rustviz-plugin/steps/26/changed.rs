#![allow(unused)]

fn change(c: bool, mut x: String) {
    let r = &x;
    if c {
        x.push_str("!");
    } else {
    }
}

fn again(c: bool, mut x: String) {
    let r = &x;
    if c { x.push_str("!"); }
    x.push_str("?");
}
