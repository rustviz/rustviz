// #2020 sibling: the inner loop moves s and breaks, then the outer loop
// breaks. Both heads run with s owned; after the inner loop s may have
// been moved (`0..m` may be empty).
fn inner_moves(n: u32, m: u32) {
    let s = String::from("a");
    for _ in 0..n {
        for _ in 0..m {
            drop(s);
            break;
        }
        break;
    }
}
fn main() {
    inner_moves(2, 2);
}
