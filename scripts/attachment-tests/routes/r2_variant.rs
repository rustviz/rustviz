enum Shape {
    Circle(String), Square(String), Empty
}
fn area(s: Shape) -> usize {
    let x = String::from("shape");
    match s {
        Shape::Circle(c) => c.len() + x.len(),
        Shape::Square(a) => a.len() * x.len(),
        _ => { drop(x); 0 },
    }
}
fn main() { let _ = area(Shape::Empty); }
