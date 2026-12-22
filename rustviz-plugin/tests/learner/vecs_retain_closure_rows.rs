fn main() {
    let limit = 10;
    let mut prices = vec![4, 12, 9, 30];
    let mut removed = 0;
    prices.retain(|price| {
        if *price > limit {
            removed += 1;
            false
        } else {
            true
        }
    });
    println!("removed {removed}");
    println!("{:?}", prices);
}
