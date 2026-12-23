struct Pet {
    name: String,
    tricks: u32,
}

impl Pet {
    fn name(&self) -> &str {
        &self.name
    }

    fn rename(&mut self, name: String) -> String {
        let old = self.name.clone();
        self.name = name;
        old
    }

    fn learn(&mut self) {
        self.tricks += 1;
    }
}

fn main() {
    let mut pet = Pet { name: String::from("Bello"), tricks: 0 };
    println!("Meet {}", pet.name());

    let old = pet.rename(String::from("Milo"));
    pet.learn();
    let name = pet.name();
    println!("{} used to be {}", name, old);
    println!("Tricks: {}", pet.tricks);
}
