use std::ops::{Add, AddAssign};
#[derive(Clone, Copy, Debug)]
struct Point {
    x: i32,
    y: i32,
}
impl Add for Point {
    type Output = Point;
    fn add(self, other: Point) -> Point {
        Point { x: self.x + other.x, y: self.y + other.y }
    }
}
impl AddAssign for Point {
    fn add_assign(&mut self, other: Point) {
        self.x += other.x;
        self.y += other.y;
    }
}
fn main() {
    let start = Point { x: 1, y: 2 };
    let step = Point { x: 3, y: 0 };
    let mut pos = start + step;
    for _ in 0..2 {
        pos += step;
    }
    println!("{start:?} -> {pos:?}");
}
