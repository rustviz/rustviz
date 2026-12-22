use std::collections::HashMap;

fn main() {
    let mut prices = HashMap::from([("tea", 3), ("cake", 8)]);
    for price in prices.values_mut() {
        if *price > 5 {
            *price -= 1;
            continue;
        }
        *price += 1;
    }
    let total: i32 = prices.values().sum();
    println!("{total}");
    prices.insert("pie", total);
}
