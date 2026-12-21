fn first() {
    let value = String::from("first");
    let moved = value;
    assert_eq!(moved, "first");
}
fn second() {
    let value = String::from("second");
    let moved = value;
    assert_eq!(moved, "second");
}
fn main() {
    first();
    second();
}
