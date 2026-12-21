fn main() {
    let item = Some(String::from("old"));
    let show = move || match item {
        Some(text) => text,
        None => String::new(),
    };
    assert_eq!(show(), "old");
}
