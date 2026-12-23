trait Shape {
    fn name(&self) -> &str;

    fn describe(&self) -> String {
        format!("This is a {}", self.name())
    }
}

struct Circle(String);
struct Star;

impl Shape for Circle {
    fn name(&self) -> &str {
        &self.0
    }
}

impl Shape for Star {
    fn name(&self) -> &str {
        "star"
    }

    fn describe(&self) -> String {
        String::from("Twinkle!")
    }
}

fn main() {
    let label = String::from("small circle");
    let circle = Circle(label);
    let shapes: [&dyn Shape; 2] = [&circle, &Star];
    for shape in shapes {
        println!("{}", shape.describe());
    }
}
