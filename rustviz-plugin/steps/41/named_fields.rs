#![allow(unused)]

struct Pair {
    left: u8,
    right: u8,
}

impl Pair {
    fn left(&self) -> &u8 { &self.left }
    fn right(&self) -> &u8 { &self.right }
}

fn read(mut p: Pair) {
    let a = p.left();
    let b = p.right();
    let x = a;
    let y = b;
    let moved = p;
}
