enum Shape {
    Circle(f64),
    Named(String),
}
fn main() {
    let shapes = vec![Shape::Circle(1.5), Shape::Named(String::from("blob"))];
    let mut names = Vec::new();
    for shape in shapes {
        if matches!(shape, Shape::Circle(r) if r > 1.0) {
            println!("big circle");
            continue;
        }
        if let Shape::Named(name) = shape {
            names.push(name);
        }
    }
    println!("{names:?}");
}
