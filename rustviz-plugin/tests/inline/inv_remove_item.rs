struct Inventory {
    items: Vec<String>,
}

impl Inventory {
    fn new() -> Self {
        Inventory { items: Vec::new() }
    }

    fn add(&mut self, item: String) {
        self.items.push(item);
    }

    fn remove(&mut self, name: &str) -> Option<String> {
        let position = self.items.iter().position(|item| item == name)?;
        let removed = self.items.remove(position);
        Some(removed)
    }
}

fn main() {
    let mut inventory = Inventory::new();
    inventory.add(String::from("rope"));
    inventory.add(String::from("torch"));

    match inventory.remove("rope") {
        Some(item) => println!("Removed {}", item),
        None => println!("Nothing to remove"),
    }
    println!("{} items left", inventory.items.len());
}
