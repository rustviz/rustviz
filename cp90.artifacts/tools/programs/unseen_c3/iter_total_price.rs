struct Item {
    name: String,
    price: u32,
    amount: u32,
}

fn total(items: &[Item]) -> u32 {
    items.iter().map(|item| item.price * item.amount).sum()
}

fn names(items: &[Item]) -> Vec<&str> {
    items.iter().map(|item| item.name.as_str()).collect()
}

fn main() {
    let items = vec![
        Item { name: String::from("pen"), price: 2, amount: 10 },
        Item { name: String::from("notebook"), price: 5, amount: 3 },
    ];
    let list = names(&items);
    println!("Items: {}", list.join(", "));
    println!("Total: {}", total(&items));
}
