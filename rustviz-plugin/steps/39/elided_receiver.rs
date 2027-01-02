#![allow(unused)]

struct S;
type A = S;

impl S {
    fn ordinary(&self, y: &u8) -> &str { "" }
    fn aliased(self: &A, y: &u8) -> &str { "" }
}

fn direct(mut s: S, mut y: u8) {
    let z = s.ordinary(&y);
    y = 1;
    let q = z;
    s = S;
}

fn alias(mut s: S, mut y: u8) {
    let z = s.aliased(&y);
    s = S;
    let q = z;
    y = 1;
}
