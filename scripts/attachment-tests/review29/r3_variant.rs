enum Shape { Square { label: String, side: u32 }, Circle(String) }
fn draw(s: Shape) {
    match s {
        Shape::Square { label, .. } => {
            drop(label);
        }
        Shape::Circle(name) => {
            drop(name);
        }
    }
}
fn main() { draw(Shape::Circle(String::new())); }
