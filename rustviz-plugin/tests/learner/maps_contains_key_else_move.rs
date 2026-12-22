use std::collections::HashMap;

fn main() {
    let mut ages = HashMap::from([(String::from("Ann"), 30)]);
    let name = String::from("Bob");
    if ages.contains_key(&name) {
        println!("{name} is known");
    } else {
        ages.insert(name, 25);
    }
    println!("{}", ages.len());
}
