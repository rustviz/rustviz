struct Item {
    name: String,
}

fn find(items: &mut [Item]) -> Option<&mut Item> {
    for item in items.iter_mut() {
        if item.name.is_empty() {
            return Some(item);
        }
    }
    None
}

fn main() {
    let mut items = [Item { name: String::new() }];
    if let Some(item) = find(&mut items) {
        item.name.push('x');
    }
    println!("{}", items[0].name);
}
