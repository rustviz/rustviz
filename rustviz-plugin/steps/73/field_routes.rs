#![allow(unused)]

struct Point {
    x: u32,
    y: u32,
}

fn directly(p: &Point) -> u32 {
    p.x
}

fn explicit(p: &Point) -> u32 {
    (*p).y
}

fn boxed(p: Box<Point>) -> u32 {
    p.x
}

fn boxed_star(p: Box<Point>) -> u32 {
    (*p).y
}

fn temporary(p: Point) -> u32 {
    (&p).x
}

struct Plot {
    origin: Point,
}

fn nested(plot: &Plot) -> u32 {
    plot.origin.x
}

fn via(plot: &Plot) -> u32 {
    let p = &plot.origin;
    p.x
}

#[repr(packed)]
struct Packed {
    byte: u8,
}

fn packed(p: &Packed) -> u8 {
    p.byte
}

struct Wrapper {
    inner: Point,
}
impl std::ops::Deref for Wrapper {
    type Target = Point;
    fn deref(&self) -> &Point {
        &self.inner
    }
}

fn custom(p: Wrapper) -> u32 {
    p.x
}

fn explicit_custom(p: Wrapper) -> u32 {
    (*p).y
}

fn after(p: &mut Point) {
    p.x += 1;
}
