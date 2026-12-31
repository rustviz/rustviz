#![allow(unused)]
fn show(s: &String) {}
fn take(s: String) {}

fn plain(c: bool, s: String) {
    if c { show(&s); }
    take(s);
}

fn holder(c: bool, s: String) {
    let r = &s;
    if c { show(r); }
}

fn carried(b: bool, x: String, y: String) {
    let r = if b { &x } else { &y };
    show(r);
}

fn after(n: usize, s: String) {
    if let 0 = n { show(&s); }
    take(s);
}
