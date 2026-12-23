trait Shape {
    fn name(&self) -> String;
    fn corners(&self) -> u32;
}

struct Triangle;
struct Hexagon;

impl Shape for Triangle {
    fn name(&self) -> String {
        String::from("triangle")
    }
    fn corners(&self) -> u32 {
        3
    }
}

impl Shape for Hexagon {
    fn name(&self) -> String {
        String::from("hexagon")
    }
    fn corners(&self) -> u32 {
        6
    }
}

fn describe(shape: &dyn Shape) {
    println!("a {} has {} corners", shape.name(), shape.corners());
}

fn main() {
    let triangle = Triangle;
    describe(&triangle);
    describe(&Hexagon);
}
