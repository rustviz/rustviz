#![allow(unused)]
fn compare(x: &String, y: &String) {}
fn take(s: String) {}

fn twice(c: bool, mut x: String, mut y: String) {
    if c {
        compare(&x, &y);
    }
    compare(&x, &x);
    take(x);
}

fn two_lines(c: bool, mut s: String) {
    if c {
        compare(
            &s,
            &s
        );
    }
    take(s);
}
