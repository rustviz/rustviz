fn main() {
    let mut prices = vec![3, 8, 15];

    for price in &mut prices {
        *price *= 2;
    }

    for price in &prices {
        println!("New price: {}", price);
    }

    prices.push(100);
    println!("{} prices", prices.len());
}
