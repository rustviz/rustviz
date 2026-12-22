struct Slot {
    item: Option<String>,
}
fn peek(slot: &Slot) -> &str {
    match &slot.item {
        Some(item) => item,
        None => "empty",
    }
}
fn main() {
    println!("{}", peek(&Slot { item: None }));
}
