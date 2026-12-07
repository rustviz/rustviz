// CR12 (crfix2): `v.push(v[0].clone())`: the indexing borrows v (shared)
// while push's `&mut v` is only reserved; it compiles (two-phase borrow).
fn main() {
    let mut v = vec![String::from("a")];
    v.push(v[0].clone());
    println!("{}", v.len());
}
