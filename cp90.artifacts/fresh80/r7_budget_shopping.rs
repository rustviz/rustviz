struct Product {
    name: String,
    price: u32,
}

fn main() {
    let products = vec![
        Product { name: String::from("rice"), price: 4 },
        Product { name: String::from("wine"), price: 30 },
        Product { name: String::from("salt"), price: 1 },
    ];
    let mut budget = 10;
    let mut basket: Vec<&Product> = Vec::new();

    for product in &products {
        if product.price > budget {
            println!("{} is too expensive", product.name);
            continue;
        }
        budget -= product.price;
        basket.push(product);
    }

    for product in basket {
        println!("Bought {}", product.name);
    }
    println!("{} left, {} products seen", budget, products.len());
}
