trait Shape {
    fn area(&self) -> f64;
}

struct Square(f64);
struct Circle(f64);

impl Shape for Square {
    fn area(&self) -> f64 { self.0 * self.0 }
}

impl Shape for Circle {
    fn area(&self) -> f64 { 3.14 * self.0 * self.0 }
}

fn main() {
    let shapes: Vec<Box<dyn Shape>> = vec![Box::new(Square(2.0)), Box::new(Circle(1.0))];
    let mut biggest: Option<&dyn Shape> = None;
    for shape in &shapes {
        match biggest {
            Some(b) if b.area() >= shape.area() => continue,
            _ => biggest = Some(shape.as_ref()),
        }
    }
    if let Some(shape) = biggest {
        println!("{}", shape.area());
    }
}
