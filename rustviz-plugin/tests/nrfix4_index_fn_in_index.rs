// nrfix4 (CR48): a function the student named `index` called inside an
// indexing, `v[index(&v)]`: two shared loans of v on one row, one passed
// to index (it ends when index returns) and one to the indexing (it ends
// when len returns).
fn index(v: &Vec<String>) -> usize {
    v.len() - 1
}

fn main() {
    let v = vec![String::from("a"), String::from("b")];
    let n = v[index(&v)].len();
    println!("{}", n);
}
