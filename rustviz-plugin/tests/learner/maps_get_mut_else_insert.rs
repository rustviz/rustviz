use std::collections::HashMap;

fn main() {
    let sales = [("apple", 3), ("pear", 1), ("apple", 4)];
    let mut totals = HashMap::new();
    for (fruit, amount) in sales {
        if let Some(total) = totals.get_mut(fruit) {
            *total += amount;
        } else {
            totals.insert(fruit, amount);
        }
    }
    println!("{:?}", totals.get("apple"));
}
