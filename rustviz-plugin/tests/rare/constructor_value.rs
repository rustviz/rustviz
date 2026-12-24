// A variant constructor can itself be a value. "The function item
// is Copy" belongs to make. "p holds a Pair" belongs to its result.
enum Pair { Both(u8, u8) }
fn main() {
    let make = Pair::Both;
    let p = make(1, 2);
    let _ = p;
}
