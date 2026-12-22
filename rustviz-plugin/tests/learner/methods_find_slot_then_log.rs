struct Inventory {
    items: Vec<(String, u32)>,
    log: Vec<String>,
}
impl Inventory {
    fn restock(&mut self, name: &str, n: u32) -> bool {
        let items = &mut self.items;
        let Some(slot) = items.iter_mut().find(|(k, _)| k == name) else {
            self.log.push(format!("no {name}"));
            return false;
        };
        slot.1 += n;
        self.log.push(format!("{name} now {}", slot.1));
        true
    }
}
fn main() {
    let mut shop = Inventory { items: vec![(String::from("nail"), 5)], log: vec![] };
    let ok = shop.restock("nail", 10);
    shop.restock("screw", 1);
    println!("{ok} {:?} {:?}", shop.items, shop.log);
}
