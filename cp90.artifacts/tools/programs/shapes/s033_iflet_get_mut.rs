fn main() {
    let mut prices = vec![10, 20, 30];
    if let Some(price) = prices.get_mut(1) {
        *price += 5;
    }
    prices.push(40);
    println!("{prices:?}");
}
