fn main() {
    let mut input = Some(String::from("a"));
    let alias = &mut input;
    let output = Some(alias.take());
    assert_eq!(output.as_ref().unwrap().as_deref(), Some("a"));
    assert!(input.is_none());
}
