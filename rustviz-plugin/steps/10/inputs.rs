#![allow(unused)]

fn incoming(s: &String, n: &i32, word: &str) {
    let r: &String = s;
    let mut saved: &i32;
    saved = n;
    let text = word;
}

fn literals() {
    let a = "left";
    let b: &str = { a };
    let c: &str = "right";
}

fn later(mut n: u32) {
    let r: &u32;
    r = &n;
    let again = r;
    n = 4;
}

fn second(mut r: &i32) {
    r = r;
}

fn twice(x: i32, y: i32) {
    let mut r = &x;
    r = &y;
}
