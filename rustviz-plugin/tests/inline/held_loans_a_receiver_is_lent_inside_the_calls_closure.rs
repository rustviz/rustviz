use std::collections::HashMap;

fn main() {
    let mut stock = HashMap::from([("nail", 3), ("bolt", 0)]);
    stock.retain(|name, left| {
        println!("{name}");
        *left > 0
    });
    println!("{}", stock.len());
}
