struct Product {
    name: String,
    price: f64,
}

fn discount_all(products: &mut Vec<Product>, percent: f64) {
    for product in products.iter_mut() {
        product.price *= 1.0 - percent / 100.0;
    }
}

fn main() {
    let mut products = vec![
        Product { name: String::from("Lamp"), price: 30.0 },
        Product { name: String::from("Chair"), price: 85.0 },
    ];

    discount_all(&mut products, 15.0);

    let first = &mut products[0];
    first.name.push_str(" (sale)");
    first.price -= 1.0;

    for product in &products {
        println!("{}: {:.2}", product.name, product.price);
    }
}
