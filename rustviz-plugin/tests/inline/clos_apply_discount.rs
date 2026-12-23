fn apply_to_all<F>(prices: &mut Vec<u32>, change: F)
where
    F: Fn(u32) -> u32,
{
    for price in prices.iter_mut() {
        *price = change(*price);
    }
}

fn main() {
    let mut prices = vec![100, 250, 80];
    let discount = 15;

    let reduce = |price| price - discount;
    apply_to_all(&mut prices, reduce);
    println!("After the discount: {:?}", prices);

    apply_to_all(&mut prices, |price| price * 2);
    println!("After doubling: {:?}", prices);

    let expensive = prices.iter().filter(|price| **price > 150).count();
    println!("{} prices are above 150", expensive);
}
