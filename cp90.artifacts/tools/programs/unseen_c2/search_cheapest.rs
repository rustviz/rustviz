#[derive(Debug)]
struct Product {
    name: String,
    price: u32,
}

fn cheapest(products: &[Product]) -> Option<&Product> {
    products.iter().min_by_key(|p| p.price)
}

fn main() {
    let mut products = vec![
        Product { name: "Keyboard".to_string(), price: 45 },
        Product { name: "Mouse".to_string(), price: 20 },
        Product { name: "Monitor".to_string(), price: 180 },
    ];

    if let Some(product) = cheapest(&products) {
        println!("Cheapest: {} for {}", product.name, product.price);
    }

    products.sort_by(|a, b| b.price.cmp(&a.price));
    let first = &products[0];
    println!("Most expensive: {:?}", first);
}
