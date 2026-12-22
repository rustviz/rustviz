enum Shape {
    Dot,
    Circle(f64),
}

fn main() {
    let shapes = vec![Shape::Dot, Shape::Circle(2.0)];
    let mut round = 0;
    for shape in &shapes {
        if !matches!(shape, Shape::Circle(r) if *r > 1.0) {
            continue;
        }
        round += 1;
    }
    println!("{round} of {}", shapes.len());
}
