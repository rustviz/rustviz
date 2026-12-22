fn main() {
    let prices = vec![4, 6, 9];
    let total = prices.iter().fold(0, |sum, price| sum + price);
    if total > 15 {
        println!("too much for {} items", prices.len());
        return;
    }
    println!("{total}");
}
