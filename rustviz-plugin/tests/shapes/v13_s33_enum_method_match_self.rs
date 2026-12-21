// shape: patterns: an enum method matching on self.
// Found by ver13 (probes/shapes/s33_enum_method_match_self.rs).
enum Shape {
    Circle(f64),
    Label(String),
}

impl Shape {
    fn describe(&self) -> String {
        match self {
            Shape::Circle(r) => format!("r={r}"),
            Shape::Label(s) => s.clone(),
        }
    }
}

fn main() {
    let shapes = vec![Shape::Circle(1.0), Shape::Label(String::from("x"))];
    for s in &shapes {
        let d = s.describe();
        println!("{d}");
    }
}
