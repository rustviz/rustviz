struct Shelf {
    items: Vec<u32>,
    limit: u32,
}

impl Shelf {
    fn tidy(&mut self) {
        self.items.retain(|weight| {
            let keep = *weight <= self.limit;
            keep
        });
        println!("{}", self.items.len());
    }
}

fn main() {
    Shelf { items: vec![2, 90], limit: 10 }.tidy();
}
