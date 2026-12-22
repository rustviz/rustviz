use std::collections::BTreeMap;

fn main() {
    let mut stock = BTreeMap::from([("cups", 2), ("pens", 40), ("maps", 0)]);
    let mut ordered = Vec::new();
    for (name, count) in &mut stock {
        if *count > 5 {
            continue;
        }
        *count += 10;
        ordered.push(*name);
    }
    stock.insert("bags", 1);
    println!("{ordered:?}");
    println!("{stock:?}");
}
