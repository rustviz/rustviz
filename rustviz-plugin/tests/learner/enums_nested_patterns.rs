struct Point {
    x: i32,
    y: i32,
}
enum Shape {
    Circle { center: Point, name: String },
    Line(Point, Point),
}

fn main() {
    let shape = Shape::Circle { center: Point { x: 1, y: 2 }, name: String::from("sun") };
    let other = Shape::Line(Point { x: 0, y: 0 }, Point { x: 3, y: 4 });
    for s in [shape, other] {
        match s {
            Shape::Circle { center: Point { x, .. }, name } => {
                println!("{name} at {x}");
            }
            Shape::Line(Point { x: x1, .. }, Point { x: x2, y }) => {
                println!("{x1} to {x2}, {y}");
            }
        }
    }
}
