trait Shape {
    fn area(&self) -> i32;
}

struct Rect {
    width: i32,
    height: i32,
}

impl Shape for Rect {
    fn area(&self) -> i32 {
        self.width * self.height
    }
}

fn print_area(shape: &impl Shape) {
    println!("area: {}", shape.area());
}

fn consume(shape: Box<dyn Shape>) -> i32 {
    shape.area()
}

fn main() {
    let rect = Rect {
        width: 4,
        height: 6,
    };
    print_area(&rect);
    let boxed: Box<dyn Shape> = Box::new(rect);
    let area = consume(boxed);
    println!("the box is gone, the area was {}", area);
}
