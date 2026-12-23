#[derive(Debug)]
struct Point {
    x: i32,
    y: i32,
}

impl Point {
    fn parse(text: &str) -> Option<Point> {
        let (left, right) = text.split_once(',')?;
        let x = left.trim().parse().ok()?;
        let y = right.trim().parse().ok()?;
        Some(Point { x, y })
    }
}

fn main() {
    let input = String::from("3, 4");
    let Some(point) = Point::parse(&input) else {
        println!("Could not read '{}'", input);
        return;
    };

    println!("Read {:?}", point);
    println!("Distance squared: {}", point.x * point.x + point.y * point.y);
}
