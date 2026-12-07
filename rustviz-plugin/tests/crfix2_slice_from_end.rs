// CR74 (crfix2): `[a, mid @ .., z]` binds z to the last element and
// `[.., p, q]` binds p to the second-to-last and q to the last (rustc:
// the same patterns print "ac bc" for ["a", "b", "c"]). MIR counts them
// from the end as 1 and 2.
fn ends(v: &[String]) -> usize {
    let [_a, _mid @ .., z] = v else { return 0 };
    z.len()
}
fn tail2(v: &[String]) -> usize {
    let [.., p, q] = v else { return 0 };
    let n = p.len();
    n + q.len()
}
fn main() {
    let v = vec![String::from("a"), String::from("b"), String::from("c")];
    println!("{} {}", ends(&v), tail2(&v));
}
