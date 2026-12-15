fn main() {
    let old = String::from("a");
    let mut item = Some(old);
    *item.as_mut().unwrap() = String::from("xyz");
    let n = item.map(|s| s.len());
    assert_eq!(n, Some(3));
}
