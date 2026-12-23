fn main() {
    let prices = vec![4, 10, 7, 3];

    let mut by_index = 0;
    for i in 0..prices.len() {
        by_index += prices[i];
    }

    let mut by_reference = 0;
    for price in &prices {
        by_reference += price;
    }

    println!("by index: {}", by_index);
    println!("by reference: {}", by_reference);
    println!("prices: {:?}", prices);
}
