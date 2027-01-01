fn main() {
    let mut basket = Vec::new();
    basket.push(3);
    basket.push(6);
    let mut total = 0;
    for price in basket {
        total += price;
    }
    let member = true;

    if total >= 20 && member {
        println!("You get a discount.");
    } else if member || total >= 10 {
        println!("You get a stamp.");
    } else {
        println!("The total is {total}.");
    }
}
