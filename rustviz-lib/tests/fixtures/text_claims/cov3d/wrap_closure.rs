fn main() {
    let n = 3;
    let make = || "x".repeat(n);
    let filled = Some(make());
    assert_eq!(filled.as_deref(), Some("xxx"));
}
