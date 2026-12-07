// CR14: `&v[0]` written over two lines borrows v (through Index::index)
// for first; the borrow takes effect on the statement's last row, so v's
// lend and first's acquire are on one row, joined by the borrow arrow.
fn main() {
    let v = vec![String::from("a"), String::from("b")];
    let first = &v
        [0];
    println!("{}", first);
}
