#![allow(unused)]

fn same(c: bool, mut x: String) {
    let r = &x;
    if c {
        x = x;
    }
}

fn new_word(c: bool, mut x: String, y: String) {
    let r = &x;
    if c {
        x = y;
    }
}

fn exclusive(c: bool, mut x: String) {
    let r = &x;
    if c {
        change(&mut x);
    }
}

fn change(s: &mut String) {}
