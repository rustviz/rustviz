struct Order {
    items: Vec<String>,
    paid: bool,
}

fn check(order: &mut Order) {
    let items = &order.items;
    match items.first() {
        Some(item) => {
            println!("first {item}");
            println!("{}", items.len());
        }
        None => {
            println!("empty");
            println!("{}", items.len());
        }
    }
    order.paid = true;
}
