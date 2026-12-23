struct Part {
    name: String,
    stock: u32,
    minimum: u32,
}

impl Part {
    fn is_low(&self) -> bool {
        self.stock < self.minimum
    }
}

fn main() {
    let parts = vec![
        Part { name: "bolt".to_string(), stock: 5, minimum: 20 },
        Part { name: "washer".to_string(), stock: 80, minimum: 50 },
        Part { name: "nut".to_string(), stock: 12, minimum: 30 },
    ];

    let mut order = Vec::new();
    for part in &parts {
        if part.is_low() {
            let missing = part.minimum - part.stock;
            order.push((&part.name, missing));
        }
    }

    for (name, amount) in &order {
        println!("Order {} of {}", amount, name);
    }
    println!("Checked {} parts", parts.len());
}
