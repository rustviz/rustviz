fn main() {
    let mut x = Some(String::from("abc"));
    let y = x.take();
    let r = &x;
    assert!(r.is_none());
    assert_eq!(y.unwrap(), "abc");
}
