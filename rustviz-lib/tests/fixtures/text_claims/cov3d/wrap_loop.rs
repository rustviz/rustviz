fn make(n: usize) -> String {
    "a".repeat(n)
}
fn main() {
    for n in 0..3 {
        let item = Some(make(n));
        assert_eq!(item.as_ref().unwrap().len(), n);
    }
}
