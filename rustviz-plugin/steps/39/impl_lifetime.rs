#![allow(unused)]

struct Bound;
struct Free;

impl<'a: 'b, 'b> Bound {
    fn take(&'a self, y: &'b u8) -> &'b u8 { y }
}

impl<'a, 'b> Free {
    fn take(&'a self, y: &'b u8) -> &'b u8 { y }
}

fn both(mut s: Bound, mut y: u8) {
    let r = s.take(&y);
    let q = r;
    s = Bound;
    y = 0;
}

fn one(mut s: Free, mut y: u8) {
    let r = s.take(&y);
    s = Free;
    let q = r;
    y = 0;
}
