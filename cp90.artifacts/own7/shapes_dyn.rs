trait Shape {
    fn area(&self) -> f64;
    fn scale(&mut self, by: f64);
}

struct Circle(f64);
struct Rect { w: f64, h: f64 }

impl Shape for Circle {
    fn area(&self) -> f64 { 3.14 * self.0 * self.0 }
    fn scale(&mut self, by: f64) { self.0 *= by; }
}

impl Shape for Rect {
    fn area(&self) -> f64 { self.w * self.h }
    fn scale(&mut self, by: f64) {
        self.w *= by;
        self.h *= by;
    }
}

fn largest(shapes: &[Box<dyn Shape>]) -> Option<&dyn Shape> {
    let mut best: Option<&dyn Shape> = None;
    for shape in shapes {
        if best.map_or(true, |b| shape.area() > b.area()) {
            best = Some(shape.as_ref());
        }
    }
    best
}

fn main() {
    let mut shapes: Vec<Box<dyn Shape>> = vec![Box::new(Circle(1.0))];
    let rect = Rect { w: 2.0, h: 3.0 };
    shapes.push(Box::new(rect));
    for shape in shapes.iter_mut() {
        shape.scale(2.0);
    }
    if let Some(shape) = largest(&shapes) {
        println!("{:.1}", shape.area());
    }
}
