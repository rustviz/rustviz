struct Shop {
    names: Vec<String>,
    counts: Vec<u32>,
}

impl Shop {
    fn sell(&mut self, index: usize, amount: u32) -> Result<u32, String> {
        if index >= self.counts.len() {
            return Err(String::from("no such item"));
        }
        if self.counts[index] < amount {
            let message = format!("not enough {}", self.names[index]);
            return Err(message);
        }
        self.counts[index] -= amount;
        Ok(self.counts[index])
    }
}

fn main() {
    let mut shop = Shop {
        names: vec![String::from("apples"), String::from("pears")],
        counts: vec![10, 2],
    };

    match shop.sell(1, 5) {
        Ok(left) => println!("{} left", left),
        Err(reason) => println!("Could not sell: {}", reason),
    }
    println!("We sell {} kinds of fruit", shop.names.len());
}
