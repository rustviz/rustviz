use std::collections::HashMap;

struct Shop {
    stock: HashMap<String, u32>,
}

impl Shop {
    fn buy(&mut self, item: &str, count: u32) -> Result<u32, String> {
        let available = match self.stock.get_mut(item) {
            Some(number) => number,
            None => return Err(format!("We don't sell {}", item)),
        };
        if *available < count {
            return Err(format!("Only {} {} left", available, item));
        }
        *available -= count;
        Ok(*available)
    }
}

fn main() {
    let mut stock = HashMap::new();
    stock.insert(String::from("apples"), 10);
    let mut shop = Shop { stock };

    for (item, count) in [("apples", 4), ("apples", 8), ("pears", 1)] {
        match shop.buy(item, count) {
            Ok(left) => println!("Bought {} {}, {} left", count, item, left),
            Err(reason) => println!("Sorry: {}", reason),
        }
    }
}
