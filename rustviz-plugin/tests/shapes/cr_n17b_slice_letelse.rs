// shape: slices: let-else slice patterns counting elements from the end.
// Found by crtri (probes/src/n17b_slice_letelse.rs); class CR74.
fn ends(v: &[String]) -> usize {
    let [a, mid @ .., z] = v else { return 0 };
    a.len() + mid.len() + z.len()
}
fn tail2(v: &[String]) -> usize {
    let [.., p, q] = v else { return 0 };
    p.len() + q.len()
}
fn main() {
    let v = vec![String::from("a"), String::from("b"), String::from("c")];
    println!("{} {}", ends(&v), tail2(&v));
}
