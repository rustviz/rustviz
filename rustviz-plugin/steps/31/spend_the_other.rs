#![allow(unused)]

fn choose(mut a: String, mut b: String, c: bool) {
    let r;
    r = if let false = c {
        take(a);
        &b
    } else {
        take(b);
        &a
    };
    show(r);
}

fn take(text: String) {}
fn show(text: &String) {}
