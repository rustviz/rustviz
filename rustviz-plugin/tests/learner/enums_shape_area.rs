enum Shape {
    Circle(f64),
    Rect { w: f64, h: f64 },
    Named(String, f64),
}
impl Shape {
    fn area(&self) -> f64 {
        match self {
            Shape::Circle(r) => 3.14 * r * r,
            Shape::Rect { w, h } => w * h,
            Shape::Named(name, a) => {
                println!("{name}");
                *a
            }
        }
    }
}
fn main() {
    let s = Shape::Rect { w: 2.0, h: 3.0 };
    let t = Shape::Named(String::from("blob"), 1.5);
    let total = s.area() + t.area() + Shape::Circle(1.0).area();
    println!("{total}");
}
