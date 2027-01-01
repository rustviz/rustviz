#![allow(unused)]

struct P(u8);

impl P {
    fn new(n: u8) -> P { P(n) }
    fn again(n: u8) -> Self { Self::new(n) }
}

fn plain(n: u8) -> P { P(n) }

fn build(n: u8) {
    let first = P::new(n);
    let other = plain(n);
    let third = P::again(n);
    let last = first;
}
