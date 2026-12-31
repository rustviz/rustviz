#![allow(unused)]

fn swap(mut a: String, mut b: String) {
    let t = a; a = b; b = t;
}

fn old(a: i32, mut b: i32) {
    let c = b; b = a;
}
fn new(a: i32, mut b: i32) {
    b = a; let c = b;
}
fn overwrite(a: i32, mut b: i32, c: i32) {
    b = a; b = c;
    b = a; b = 0; let d = b;
}

fn take(s: String) {}
fn last(n: i32, s: String) {
    n;
    take(s)
}

fn keep(s: String) -> String { s }
fn around(mut x: String) {
    x = keep(x);
}
