// CR12 (crfix2): the reservation is made on line 5, len reads v on line 6,
// and insert's mutable borrow starts only at the call (activation).
fn main() {
    let mut v = vec![1, 2];
    v.insert(
        v.len(),
        3,
    );
    println!("{:?}", v);
}
