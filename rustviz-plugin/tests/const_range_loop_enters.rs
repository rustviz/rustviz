// crfix1 CR22: `-1..1` is a constant non-empty range, so the loop runs at
// least once; with the `break` it runs exactly once and s is always moved.
fn main() {
    let s = String::from("a");
    for _ in -1..1 {
        drop(s);
        break;
    }
}
