fn main() {
    let input = String::from("hello");
    let s = input.as_str(
    );
    assert_eq!(s.as_bytes(
    ), b"hello");
    assert_eq!(input.len(), 5);
}
