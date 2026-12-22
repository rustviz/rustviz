// Fixed error[E0507]: cannot move out of `shape` as enum variant `Label` which is behind a shared reference
enum Shape {
    Circle(f64),
    Label(String),
    Empty,
}

fn width(shape: &Shape) -> f64 {
    match *shape {
        Shape::Circle(radius) => radius * 2.0,
        Shape::Label(ref text) if text.is_empty() => 1.0,
        Shape::Label(ref text) => text.len() as f64,
        Shape::Empty => 0.0,
    }
}

fn main() {
    let shapes = [Shape::Circle(1.5), Shape::Label(String::from("exit")), Shape::Empty];
    let mut total = 0.0;
    for shape in &shapes {
        total += width(shape);
    }
    println!("{total}");
}
