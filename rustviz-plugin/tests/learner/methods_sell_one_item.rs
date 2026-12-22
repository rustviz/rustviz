struct Item {
    name: String,
    count: u32,
}

struct Inventory {
    items: Vec<Item>,
}

impl Inventory {
    fn sell(&mut self, name: &str) -> bool {
        for item in &mut self.items {
            if item.name == name && item.count > 0 {
                item.count -= 1;
                return true;
            }
        }
        false
    }
}

fn main() {
    let pen = Item { name: String::from("pen"), count: 1 };
    let mut shop = Inventory { items: vec![pen] };
    let first = shop.sell("pen");
    let second = shop.sell("pen");
    println!("{first} {second} {}", shop.items[0].count);
}
