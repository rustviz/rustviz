trait Shape {
    fn area(&self) -> u32;
}

struct Tile(u32);

impl Shape for Tile {
    fn area(&self) -> u32 {
        self.0 * self.0
    }
}

struct Drawing {
    title: String,
    shapes: Vec<Box<dyn Shape>>,
}

impl Drawing {
    fn add(&mut self, shape: Box<dyn Shape>) {
        self.shapes.push(shape);
    }
}

fn main() {
    let title = String::from("Bathroom");
    let mut drawing = Drawing {
        title,
        shapes: vec![],
    };
    let small = Box::new(Tile(2));
    drawing.add(small);
    drawing.add(Box::new(Tile(5)));
    let area: u32 = drawing.shapes.iter().map(|shape| shape.area()).sum();
    println!("{} covers {}", drawing.title, area);
}
