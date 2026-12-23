struct TodoList {
    items: Vec<String>,
}

impl TodoList {
    fn add(&mut self, item: String) {
        self.items.push(item);
    }

    fn remove(&mut self, index: usize) -> Result<String, String> {
        if index < self.items.len() {
            Ok(self.items.remove(index))
        } else {
            Err(format!("No item with number {}", index))
        }
    }
}

fn main() {
    let mut list = TodoList { items: vec![] };
    let first = String::from("Water the plants");
    list.add(first);
    list.add(String::from("Clean the kitchen"));

    match list.remove(5) {
        Ok(item) => println!("Removed: {}", item),
        Err(e) => println!("Error: {}", e),
    }
    if let Ok(item) = list.remove(0) {
        println!("Removed: {}", item);
    }
    println!("Remaining: {:?}", list.items);
}
