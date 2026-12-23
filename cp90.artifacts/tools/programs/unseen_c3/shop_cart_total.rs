struct Item {
    name: String,
    price: f64,
    quantity: u32,
}

fn total(cart: &Vec<Item>) -> Result<f64, String> {
    if cart.is_empty() {
        return Err(String::from("The cart is empty"));
    }
    let mut sum = 0.0;
    for item in cart {
        if item.quantity == 0 {
            return Err(format!("{} has quantity 0", item.name));
        }
        sum += item.price * item.quantity as f64;
    }
    Ok(sum)
}

fn main() {
    let mut cart = Vec::new();
    println!("{:?}", total(&cart));

    let tea = Item { name: String::from("Tea"), price: 3.5, quantity: 2 };
    cart.push(tea);
    match total(&cart) {
        Ok(sum) => println!("Please pay {:.2}", sum),
        Err(e) => println!("{}", e),
    }
}
