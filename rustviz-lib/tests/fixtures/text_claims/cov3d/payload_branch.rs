fn move_one(item: Option<String>) -> usize {
    match item {
        Some(text) => text.len(),
        None => 0,
    }
}
fn main() {
    assert_eq!(move_one(Some("hi".to_owned())), 2);
    assert_eq!(move_one(None), 0);
}
