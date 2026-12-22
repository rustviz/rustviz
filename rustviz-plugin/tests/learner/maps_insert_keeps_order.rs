use std::collections::HashMap;

fn main() {
    let mut ages = HashMap::new();
    let mut order = Vec::new();
    for (name, age) in [("Mia", 9), ("Leo", 7), ("Mia", 10)] {
        let key = name.to_string();
        if !ages.contains_key(&key) {
            order.push(key.clone());
        }
        ages.insert(key, age);
    }
    for name in &order {
        println!("{name} is {}", ages[name]);
    }
}
