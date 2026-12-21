fn main() {
    let mut holder = Some(String::from("hello"));
    let saved = holder.take();
    let n = holder.map(|_| panic!("empty"));
    assert!(n.is_none());
    assert_eq!(saved.as_deref(), Some("hello"));
}
