#![allow(unused)]

fn separate(c: bool, mut x: String) {
    let r = &x;
    if c {
        show(r);
    } else {
        show(r);
    }
}

fn together(c: bool, mut x: String) {
    let r = &x;
    if c {
        show(r);
    } else {
        show(r);
    }
    show(r);
}

fn show(text: &String) {}
