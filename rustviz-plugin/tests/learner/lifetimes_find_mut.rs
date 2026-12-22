struct Item {
    name: String,
    price: u32,
}

fn find<'a>(items: &'a mut [Item], name: &str) -> Option<&'a mut Item> {
    for item in items.iter_mut() {
        if item.name == name {
            return Some(item);
        }
    }
    None
}

fn main() {
    let mut items = vec![
        Item { name: String::from("pen"), price: 2 },
        Item { name: String::from("ink"), price: 7 },
    ];
    if let Some(item) = find(&mut items, "ink") {
        item.price -= 1;
    }
    println!("{}", items[1].price);
}
