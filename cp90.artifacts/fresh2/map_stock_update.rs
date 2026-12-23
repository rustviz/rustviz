use std::collections::HashMap;

fn main() {
    let mut stock: HashMap<String, i32> = HashMap::new();
    stock.insert(String::from("milk"), 12);
    stock.insert(String::from("bread"), 3);

    let orders = vec![("milk", 2), ("eggs", 6), ("bread", 5)];

    for (product, wanted) in &orders {
        match stock.get_mut(*product) {
            Some(amount) if *amount >= *wanted => {
                *amount -= *wanted;
                println!("Sold {} {}", wanted, product);
            }
            Some(amount) => println!("Only {} {} left", amount, product),
            None => println!("We don't sell {}", product),
        }
    }

    stock.remove("bread");
    println!("{:?}", stock);
}
