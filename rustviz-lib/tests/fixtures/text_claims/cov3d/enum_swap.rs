fn main() {
    let mut first = Some(String::from("x"));
    let mut second = None;
    std::mem::swap(&mut first, &mut second);
    let expected = (&first, &second);
    println!("{expected:?}");
    assert!(first.is_none());
    assert_eq!(second.as_deref(), Some("x"));
}
