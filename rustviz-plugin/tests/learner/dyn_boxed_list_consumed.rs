trait Animal {
    fn name(&self) -> String;
}

struct Dog;

impl Animal for Dog {
    fn name(&self) -> String {
        String::from("dog")
    }
}

fn main() {
    let mut zoo: Vec<Box<dyn Animal>> = Vec::new();
    for _ in 0..2 {
        zoo.push(Box::new(Dog));
    }
    for animal in zoo {
        let name = animal.name();
        println!("{name}");
    }
}
