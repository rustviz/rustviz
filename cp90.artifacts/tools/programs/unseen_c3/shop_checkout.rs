struct Order {
    product: String,
    price: u32,
}

fn pay(order: Order, wallet: &mut u32) -> Result<String, String> {
    if order.price > *wallet {
        return Err(format!("{} is too expensive", order.product));
    }
    *wallet -= order.price;
    Ok(order.product)
}

fn shopping() -> Result<(), String> {
    let mut wallet = 50;
    let book = Order { product: String::from("Book"), price: 20 };
    let lamp = Order { product: String::from("Lamp"), price: 45 };

    let bought = pay(book, &mut wallet)?;
    println!("Bought {}, {} left", bought, wallet);
    let bought = pay(lamp, &mut wallet)?;
    println!("Bought {}, {} left", bought, wallet);
    Ok(())
}

fn main() {
    if let Err(error) = shopping() {
        println!("Stopped: {}", error);
    }
}
