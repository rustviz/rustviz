#![allow(unused)]

fn tied<'a>(x: &'a u8, y: &'a u8) {}

fn through(r: &mut u8) {
    tied(r, r);
    tied(r, r);
}

struct S;
type P<'a> = S;

impl S {
    fn f<'a: 'a>() -> &'a str { "" }
}

fn paths() {
    P::f();
    S::f();
}
