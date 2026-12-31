#![allow(unused)]

struct P(u8);

fn make(n: u8) -> P {
    P(n)
}

impl P {
    fn new(n: u8) -> P {
        P(n)
    }
}

fn construct(n: u8) -> P {
    P::new(n)
}

fn pair(mut a: u8, mut b: u8, t: (u8, u8)) {
    let u;
    u = ((a, b) = t);
}

fn ignore() {
    let u;
    u = (_ = 5);
}

fn braced(mut a: u8, mut b: u8, t: (u8, u8)) {
    let u;
    u = { (a, b) = t; };
}

fn again(n: u8) -> P {
    make(n)
}
