enum Shape {
    Circle { radius: f64 },
    Rectangle { width: f64, height: f64 },
    Square(f64),
}

impl Shape {
    fn area(&self) -> f64 {
        match self {
            Shape::Circle { radius } => 3.14 * radius * radius,
            Shape::Rectangle { width, height } => width * height,
            Shape::Square(side) => side * side,
        }
    }
}

fn main() {
    let shapes = [
        Shape::Circle { radius: 1.5 },
        Shape::Rectangle { width: 2.0, height: 4.0 },
        Shape::Square(3.0),
    ];

    let mut biggest = 0.0;
    for shape in &shapes {
        let size = shape.area();
        if size > biggest {
            biggest = size;
        }
    }
    println!("The biggest of {} shapes has area {}", shapes.len(), biggest);
}
