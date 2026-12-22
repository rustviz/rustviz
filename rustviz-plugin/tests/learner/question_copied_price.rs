// Fixed error[E0502]: cannot borrow `*prices` as mutable because it is also borrowed as immutable
use std::collections::HashMap;

fn add_large(prices: &mut HashMap<String, u32>, drink: &str) -> Option<u32> {
    let price = prices.get(drink).copied()?;
    let large = format!("large {drink}");
    prices.insert(large, price + 2);
    Some(price)
}

fn main() {
    let mut prices = HashMap::from([(String::from("tea"), 3)]);
    for drink in ["tea", "cocoa"] {
        match add_large(&mut prices, drink) {
            Some(small) => println!("{drink} from {small}"),
            None => println!("no {drink}"),
        }
    }
    println!("{}", prices.len());
}
