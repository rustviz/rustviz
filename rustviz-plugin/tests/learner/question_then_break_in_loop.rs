fn price(name: &str) -> Result<u32, String> {
    match name {
        "milk" => Ok(2),
        "bread" => Ok(3),
        _ => Err(format!("no price for {name}")),
    }
}

fn shop(names: &[&str], budget: u32) -> Result<Vec<String>, String> {
    let mut cart = Vec::new();
    let mut spent = 0;
    for name in names {
        spent += price(name)?;
        if spent > budget {
            break;
        }
        cart.push(name.to_string());
    }
    if cart.is_empty() {
        return Err(String::from("budget too small"));
    }
    Ok(cart)
}

fn main() {
    println!("{:?}", shop(&["milk", "bread", "milk"], 5));
    println!("{:?}", shop(&["milk", "cake"], 9));
}
