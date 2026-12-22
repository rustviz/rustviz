struct Shelf {
    items: Vec<(String, u32)>,
    limit: u32,
    removed: u32,
}
impl Shelf {
    fn tidy(&mut self) -> u32 {
        self.items.retain(|(_, weight)| {
            let keep = *weight <= self.limit;
            if !keep {
                self.removed += 1;
            }
            keep
        });
        self.removed
    }
}

fn main() {
    let items = vec![(String::from("vase"), 2), (String::from("anvil"), 90)];
    let mut shelf = Shelf { items, limit: 10, removed: 0 };
    let removed = shelf.tidy();
    println!("removed {removed}, kept {:?}", shelf.items);
}
