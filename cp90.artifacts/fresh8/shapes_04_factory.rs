trait Shape {
    fn draw(&self);
}

struct Dot;
struct Line(usize);

impl Shape for Dot {
    fn draw(&self) {
        println!(".");
    }
}

impl Shape for Line {
    fn draw(&self) {
        println!("{}", "-".repeat(self.0));
    }
}

fn make_shape(kind: &str) -> Option<Box<dyn Shape>> {
    match kind {
        "dot" => Some(Box::new(Dot)),
        "line" => Some(Box::new(Line(10))),
        _ => None,
    }
}

fn main() {
    for kind in ["dot", "line", "blob"] {
        match make_shape(kind) {
            Some(shape) => shape.draw(),
            None => println!("cannot make a {}", kind),
        }
    }
}
