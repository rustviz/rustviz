// The alternatives borrow the same place with distinct loan IDs.
// At the last use, say "the mutable borrow of s ends here" once.
fn main() {
    let mut s = String::new();
    let r = if s.is_empty() { &mut s } else { &mut s };
    r.push('!');
}
