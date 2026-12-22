struct Shop {
    items: Vec<String>,
    sold: u32,
}
impl Shop {
    fn sell(&mut self, name: &str) -> Option<String> {
        let spot = self.items.iter().position(|i| i == name)?;
        self.sold += 1;
        Some(self.items.remove(spot))
    }
    fn last(&self) -> Option<&String> {
        self.items.last()
    }
}
fn main() {
    let mut shop = Shop { items: vec![String::from("hat"), String::from("mug")], sold: 0 };
    let hat = shop.sell("hat");
    if let Some(item) = shop.last() {
        println!("still have {item}");
    }
    println!("{hat:?} {}", shop.sold);
}
