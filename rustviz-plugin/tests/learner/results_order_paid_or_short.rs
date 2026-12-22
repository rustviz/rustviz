struct Shortage {
    missing: u32,
}

struct Order {
    item: String,
    price: u32,
}

fn pay(order: Order, wallet: &mut u32) -> Result<String, Shortage> {
    if *wallet < order.price {
        let missing = order.price - *wallet;
        return Err(Shortage { missing });
    }
    *wallet -= order.price;
    Ok(order.item)
}

fn main() {
    let mut wallet = 10;
    let mut bag = Vec::new();
    for (name, price) in [("hat", 8), ("coat", 30)] {
        let order = Order { item: name.to_string(), price };
        match pay(order, &mut wallet) {
            Ok(item) => bag.push(item),
            Err(Shortage { missing }) => println!("{missing} short for {name}"),
        }
    }
    println!("{bag:?} {wallet}");
}
