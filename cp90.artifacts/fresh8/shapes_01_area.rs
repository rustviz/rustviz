trait Shape {
    fn area(&self) -> f64;
}

struct Circle {
    radius: f64,
}

struct Square {
    side: f64,
}

impl Shape for Circle {
    fn area(&self) -> f64 {
        3.14 * self.radius * self.radius
    }
}

impl Shape for Square {
    fn area(&self) -> f64 {
        self.side * self.side
    }
}

fn main() {
    let circle = Circle { radius: 2.0 };
    let square = Square { side: 3.0 };
    let shapes: Vec<Box<dyn Shape>> = vec![Box::new(circle), Box::new(square)];

    let mut total = 0.0;
    for shape in &shapes {
        total += shape.area();
    }
    println!("{} shapes, total area {}", shapes.len(), total);
}
