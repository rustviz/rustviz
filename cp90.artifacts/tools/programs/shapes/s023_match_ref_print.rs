enum Shape {
    Circle(f64),
    Square(f64),
}

fn main() {
    let shape = Shape::Circle(2.0);
    match &shape {
        Shape::Circle(r) => println!("circle {r}"),
        Shape::Square(side) => println!("square {side}"),
    }
    if let Shape::Square(side) = shape {
        println!("{side}");
    }
}
