#[derive(Debug)]
struct Product {
    name: String,
    price: u32,
}

impl Product {
    fn is_cheaper_than(&self, other: &Product) -> bool {
        self.price < other.price
    }
}

fn main() {
    let products = vec![
        Product { name: String::from("pen"), price: 3 },
        Product { name: String::from("notebook"), price: 7 },
        Product { name: String::from("eraser"), price: 1 },
    ];

    let mut cheapest = &products[0];
    for product in &products {
        if product.is_cheaper_than(cheapest) {
            cheapest = product;
        }
    }

    println!("The cheapest product is {}", cheapest.name);
    println!("{:?}", products);
}
