// CR74 (crfix2): `[a, mid @ .., z]` binds z to the last element and
// `[.., p, q]` binds p to the second-to-last and q to the last (rustc:
// this program prints "ac bc"). MIR counts them from the end as 1 and 2.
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
