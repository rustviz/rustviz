fn main() {
    let price = String::from("42");
    {
        let price = price.len();
        println!("inner {price}");
    }
    let price: i32 = match price.parse() {
        Ok(price) => price,
        Err(_) => 0,
    };
    if price > 10 {
        let price = price * 2;
        println!("doubled {price}");
    }
    println!("{price}");
}
