trait Animal {
    fn speak(&self) -> String;
}

struct Dog { name: String }
struct Cat;

impl Animal for Dog {
    fn speak(&self) -> String { format!("{} says woof", self.name) }
}

impl Animal for Cat {
    fn speak(&self) -> String { String::from("meow") }
}

fn adopt(name: Option<String>) -> Box<dyn Animal> {
    match name {
        Some(name) => Box::new(Dog { name }),
        None => Box::new(Cat),
    }
}

fn main() {
    let pet = adopt(Some(String::from("Rex")));
    let sound = pet.speak();
    drop(pet);
    println!("{}", sound);
}
