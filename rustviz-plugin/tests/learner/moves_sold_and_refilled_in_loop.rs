fn main() {
    let mut basket = String::from("apples");
    let mut sold = Vec::new();
    for day in 1..5 {
        if day % 2 == 0 {
            sold.push(basket);
            basket = format!("pears {day}");
        } else {
            basket.push('+');
        }
    }
    println!("{sold:?}");
    println!("{basket}");
}
