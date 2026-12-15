fn empty(change: &mut String) {
    change.clear();
}
fn main() {
    let mut first = String::from("a");
    let second = String::from("b");
    empty(&mut first);
    let chosen = if first.is_empty() { &second } else { &first };
    assert!(std::ptr::eq(chosen, &second));
}
