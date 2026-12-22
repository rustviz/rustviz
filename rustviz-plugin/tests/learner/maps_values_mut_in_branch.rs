use std::collections::HashMap;

fn main() {
    let mut stock = HashMap::from([("nails", 4), ("glue", 1)]);
    let restock = stock.len() < 3;
    if restock {
        for count in stock.values_mut() {
            *count += 10;
        }
        println!("{:?}", stock.get("glue"));
    }
    println!("{}", stock.len());
}
