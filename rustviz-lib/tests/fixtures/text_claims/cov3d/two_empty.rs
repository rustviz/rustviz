fn empty() -> Option<String> {
    None
}
fn main() {
    let pair = (empty(), empty());
    assert_eq!(pair, (None, None));
}
