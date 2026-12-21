fn main() {
    let mut item = Some(String::from("x"));
    let moved = item.take();
    if let Some(text) = moved {
        assert_eq!(text, "x");
    }
    assert!(item.is_none());
}
