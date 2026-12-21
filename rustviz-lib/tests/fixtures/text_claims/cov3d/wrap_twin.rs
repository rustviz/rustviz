fn empty() -> Option<String> {
    None
}
fn filled() -> Option<String> {
    Some(String::from("t"))
}
fn main() {
    let (a, b) = (Some(empty()), Some(filled()));
    assert_eq!(a, Some(None));
    assert_eq!(b.unwrap().as_deref(), Some("t"));
}
