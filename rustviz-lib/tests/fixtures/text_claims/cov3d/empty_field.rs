fn empty() -> Result<String, ()> {
    Err(())
}
struct Pair {
    a: Result<String, ()>,
    b: String,
}
fn main() {
    let pair = Pair {
        a: empty(),
        b: String::from("yes"),
    };
    assert_eq!(pair.a, Err(()));
    assert_eq!(pair.b, "yes");
}
