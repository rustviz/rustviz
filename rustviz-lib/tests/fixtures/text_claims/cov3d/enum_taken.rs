fn main() {
    let mut before = Some(String::from("x"));
    let taken = before.take();
    assert!(before.is_none());
    assert_eq!(taken.as_deref(), Some("x"));
}
