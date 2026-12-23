trait Shape {
    fn area(&self) -> f64;
}

struct Rectangle {
    width: f64,
    height: f64,
}

impl Shape for Rectangle {
    fn area(&self) -> f64 {
        self.width * self.height
    }
}

fn largest(shapes: &[Box<dyn Shape>]) -> Option<&Box<dyn Shape>> {
    let mut best = shapes.first()?;
    for shape in shapes {
        if shape.area() > best.area() {
            best = shape;
        }
    }
    Some(best)
}

fn main() {
    let mut shapes: Vec<Box<dyn Shape>> = Vec::new();
    for size in 1..4 {
        let width = size as f64;
        shapes.push(Box::new(Rectangle { width, height: 2.0 }));
    }
    if let Some(shape) = largest(&shapes) {
        println!("largest area: {}", shape.area());
    }
}
