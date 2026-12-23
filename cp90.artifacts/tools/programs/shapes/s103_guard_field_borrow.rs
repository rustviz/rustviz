struct Order {
    items: Vec<String>,
    paid: bool,
}

fn check(order: &mut Order) {
    let items = &order.items;
    match items.first() {
        Some(item) if items.len() > 1 => println!("{item} and more"),
        Some(item) => println!("only {item}"),
        None => println!("empty order"),
    }
    order.paid = true;
}
