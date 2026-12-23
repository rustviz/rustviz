use std::collections::HashMap;

fn slow_price(product: &str) -> u32 {
    println!("Looking up {}", product);
    product.len() as u32 * 10
}

struct PriceCache {
    prices: HashMap<String, u32>,
}

impl PriceCache {
    fn price(&mut self, product: &str) -> u32 {
        if !self.prices.contains_key(product) {
            let price = slow_price(product);
            self.prices.insert(product.to_string(), price);
        }
        self.prices[product]
    }
}

fn main() {
    let mut cache = PriceCache { prices: HashMap::new() };
    let product = String::from("coffee");
    let total = cache.price(&product) + cache.price(&product);
    println!("Two times {} costs {}", product, total);
}
