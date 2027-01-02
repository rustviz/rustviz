#![allow(unused)]

struct Box(u8);

impl Box {
    fn new(n: u8) -> Self { Self(n) }
}

fn compare(n: u8) {
    let local = Box::new(n);
    let heap = std::boxed::Box::new(n);
    let moved = local;
}
