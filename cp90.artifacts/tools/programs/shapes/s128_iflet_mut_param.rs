fn raise_first(prices: &mut Vec<u32>) {
    if let Some(price) = prices.first_mut() {
        *price += 10;
        println!("first price is now {price}");
    } else {
        prices.push(10);
    }
    prices.sort();
    println!("{prices:?}");
}
