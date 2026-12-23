trait Shape {
    fn scale(&mut self, factor: f64);
    fn perimeter(&self) -> f64;
}

struct Square {
    side: f64,
}

impl Shape for Square {
    fn scale(&mut self, factor: f64) {
        self.side *= factor;
    }

    fn perimeter(&self) -> f64 {
        self.side * 4.0
    }
}

fn double(shape: &mut dyn Shape) {
    shape.scale(2.0);
}

fn main() {
    let mut square = Square { side: 1.5 };
    let before = square.perimeter();
    double(&mut square);
    let after = square.perimeter();
    println!("before: {}, after: {}", before, after);
}
