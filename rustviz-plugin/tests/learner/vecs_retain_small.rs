fn main() {
    let limit = 10;
    let mut prices = vec![4, 12];
    prices.retain(|price| {
        *price < limit
    });
    println!("{prices:?}");
}
