struct Item {
    name: String,
    quantity: u32,
    price: f64,
}

impl Item {
    fn value(&self) -> f64 {
        self.price * self.quantity as f64
    }
}

fn total_value(items: &Vec<Item>) -> f64 {
    let mut total = 0.0;
    for item in items {
        total += item.value();
    }
    total
}

fn main() {
    let mut items = Vec::new();
    items.push(Item { name: String::from("hammer"), quantity: 4, price: 12.5 });
    items.push(Item { name: String::from("nails"), quantity: 200, price: 0.05 });

    let before = total_value(&items);
    items[0].quantity += 10;
    let after = total_value(&items);

    println!("Value went from {} to {}", before, after);
    println!("First item: {}", items[0].name);
}
