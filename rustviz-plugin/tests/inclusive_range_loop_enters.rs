// crfix1 CR22: `1..=1` (RangeInclusive::new of two constants) is non-empty.
fn main() {
    let s = String::from("a");
    for _ in 1..=1 {
        drop(s);
        break;
    }
}
