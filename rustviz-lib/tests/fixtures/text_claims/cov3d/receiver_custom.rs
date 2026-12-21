struct Sink(String);
impl Sink {
    fn push(&self) -> &str {
        &self.0
    }
}
fn main() {
    let s = Sink(String::from("yes"));
    let x = s.push(
    );
    assert_eq!(x, "yes");
}
