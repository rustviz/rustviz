#![allow(unused)]

struct Point {
    x: u32,
}

struct Plot {
    origin: Point,
}

fn before(plot: Plot) -> u32 {
    plot.origin.x
}

fn create() -> Plot {
    Plot {
        origin: Point { x: 0 },
    }
}

fn temporary() -> u32 {
    create().origin.x
}

struct Wrapped {
    point: Box<Point>,
}

fn behind(w: Wrapped) -> u32 {
    w.point.x
}

#[repr(packed)]
struct Byte {
    n: u8,
}

struct Message {
    contents: Byte,
}

fn packet(m: Message) -> u8 {
    m.contents.n
}

fn block(plot: Plot) -> u32 {
    { plot }.origin.x
}

fn after(plot: &mut Plot) {
    plot.origin.x += 1;
}
