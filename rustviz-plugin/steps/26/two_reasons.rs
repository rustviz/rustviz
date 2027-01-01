#![allow(unused)]

fn first(c: bool, mut x: String) {
    let r = &x;
    if c {
        take(x);
    } else {
        x.push_str("!");
    }
}

fn two_moves(c: bool, mut x: String) {
    let r = &x;
    if c { take(x); } else { take(x); }
}

fn take(x: String) {}
