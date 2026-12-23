struct Order {
    customer: String,
    items: Vec<String>,
    paid: bool,
}

fn pack(items: Vec<String>) -> usize {
    items.len()
}

fn main() {
    let order = Order {
        customer: String::from("Lena"),
        items: vec![String::from("tea"), String::from("honey")],
        paid: true,
    };

    let Order { customer, items, paid } = order;
    let count = pack(items);

    if paid {
        println!("Ship {} items to {}", count, customer);
    } else {
        println!("Waiting for {} to pay", customer);
    }
}
