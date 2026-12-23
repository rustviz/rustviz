fn shipping(weight: u32) -> String {
    let price;
    if weight > 30 {
        return String::from("too heavy");
    }
    price = weight * 2;
    let text = format!("{price} euros");
    println!("{text}");
    text
}
