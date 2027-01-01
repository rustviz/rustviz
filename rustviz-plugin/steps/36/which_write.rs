#![allow(unused)]
fn title() -> String { String::from("Rust") }

fn choose(c: bool, mut book: String, a: String, b: String) {
    let old = &book;
    if c {
        book = (
            a
        );
    } else {
        book = b;
    }
}

fn through(mut book: String) {
    let p = &mut book;
    let old = &*p;
    *p = (
        title()
    );
}

fn copies(c: bool, mut n: i32) {
    let mut old = &n;
    let copy = old;
    if c {
        n = 0;
    }
}
