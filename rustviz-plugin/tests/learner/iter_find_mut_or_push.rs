struct Item {
    name: String,
    count: u32,
}

fn add(items: &mut Vec<Item>, name: &str) {
    let found = items.iter_mut().find(|item| item.name == name);
    match found {
        Some(item) => item.count += 1,
        None => items.push(Item { name: name.to_string(), count: 1 }),
    }
}

fn main() {
    let mut items = Vec::new();
    add(&mut items, "pen");
    add(&mut items, "pen");
    println!("{}", items[0].count);
}
