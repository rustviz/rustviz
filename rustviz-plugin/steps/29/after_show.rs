#![allow(unused)]
fn show(s: &String) {}

fn finish(c: bool, mut s: String, t: String) {
    let r = &s;
    s = if let true = c {
        show(r);
        t
    } else {
        s
    };
}
