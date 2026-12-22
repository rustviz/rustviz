use std::collections::HashMap;

fn main() {
    let mut stock: HashMap<String, u32> = HashMap::new();
    let item = String::from("apple");
    stock.insert(item.clone(), 3);
    let total = stock.entry(item).and_modify(|n| *n += 2).or_insert(1);
    println!("{total}");
    *total += 1;
    let left = stock["apple"];
    println!("{left} left of {}", stock.len());
}
