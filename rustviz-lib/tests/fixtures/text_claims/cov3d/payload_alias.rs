fn main() {
    let mut item = Some(String::from("old"));
    let alias = &mut item;
    let saved = alias.replace(String::from("new"));
    if let Some(current) = item {
        assert_eq!(current, "new");
    }
    assert_eq!(saved.as_deref(), Some("old"));
}
