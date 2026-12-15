fn main() {
    let mut o: Option<String> = None;
    let x = Some(o.take());
    assert_eq!(x, Some(None));
}
