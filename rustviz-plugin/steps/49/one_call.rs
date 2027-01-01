#![allow(unused)]
fn show(r: &String) {}

fn once(c: bool, a: String, b: String) {
    let r = if c { &a } else { &b };
    show(r);
}

fn twice(c: bool, a: String, b: String) {
    let r = if c { &a } else { &b };
    show(r);
    show(r);
}

fn borrow_here(c: bool, a: String) {
    let b = String::new();
    let r = if c { &a } else { &b };
    show(r);
}

fn old(c: bool, a: String, b: String) {
    let q = &b;
    let r;
    if c { r = &a; } else { r = q; }
    show(r);
}

fn once_more(c: bool, a: String, b: String) {
    let r;
    if c { r = &a; } else { r = &b; }
    show(r);
}
