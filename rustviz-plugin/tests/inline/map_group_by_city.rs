use std::collections::HashMap;

struct Customer {
    name: String,
    city: String,
}

fn main() {
    let customers = vec![
        Customer { name: "Nora".to_string(), city: "Oslo".to_string() },
        Customer { name: "Luis".to_string(), city: "Lima".to_string() },
        Customer { name: "Ola".to_string(), city: "Oslo".to_string() },
    ];

    let mut by_city: HashMap<&str, Vec<&str>> = HashMap::new();
    for customer in &customers {
        let names = by_city.entry(&customer.city).or_default();
        names.push(&customer.name);
    }

    for (city, names) in &by_city {
        println!("{}: {}", city, names.join(", "));
    }
    println!("{} customers in total", customers.len());
}
