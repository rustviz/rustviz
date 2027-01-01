#![allow(unused)]

struct Choice;
impl Choice {
    fn pick<'a: 'b, 'b>(x: &'a u8, y: &'b u8) -> &'b u8 { x }
}

fn choose(mut a: u8, mut b: u8) {
    let r = Choice::pick(&a, &b);
    let q = r;
    b = 0;
}
