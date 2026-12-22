struct Slot {
    item: Option<String>,
    swaps: u32,
}
impl Slot {
    fn put(&mut self, new: String) -> Option<String> {
        let old = self.item.replace(new);
        if old.is_some() {
            self.swaps += 1;
        }
        old
    }
    fn peek(&self) -> &str {
        match &self.item {
            Some(item) => item,
            None => "empty",
        }
    }
}
fn main() {
    let mut slot = Slot { item: None, swaps: 0 };
    let first = slot.put(String::from("key"));
    let second = slot.put(String::from("coin"));
    let shown = slot.peek();
    println!("{first:?} {second:?} {shown} {}", slot.swaps);
}
