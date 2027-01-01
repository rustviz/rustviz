#![allow(unused)]

fn pair<'a: 'b, 'b>() {}

struct S;

impl S {
    fn next<'a: 'b, 'b>(i: u8) -> u8 { i }
}

fn plain() {
    pair();
    let x = S::next(1);
}

fn also(y: &u8) {
    pair();
    let z = y;
}
