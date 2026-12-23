struct Item {
    name: String,
    count: u32,
}

struct Stock {
    items: Vec<Item>,
}

impl Stock {
    fn find_mut(&mut self, name: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|item| item.name == name)
    }

    fn total(&self) -> u32 {
        self.items.iter().map(|item| item.count).sum()
    }
}

fn main() {
    let bolts = Item { name: String::from("bolts"), count: 40 };
    let nuts = Item { name: String::from("nuts"), count: 25 };
    let mut stock = Stock { items: vec![bolts, nuts] };

    if let Some(item) = stock.find_mut("nuts") {
        item.count += 10;
        println!("{}: {}", item.name, item.count);
    }
    println!("{} pieces in stock", stock.total());
}
