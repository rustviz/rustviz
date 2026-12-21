// shape: slices: slice patterns [a, mid @ .., z] and [.., p, q] on &[String] and on arrays by value.
// Found by crtri (probes/src/n17_slice_rest.rs); class CR74.
fn ends(v: &[String]) -> usize {
    match v {
        [a, mid @ .., z] => a.len() + mid.len() + z.len(),
        _ => 0,
    }
}
fn last2([.., p, q]: [String; 3]) -> usize { p.len() + q.len() }
fn mids([a, mid @ .., z]: [String; 4]) -> usize { a.len() + mid.len() + z.len() }
fn main() {
    let v = vec![String::from("a"), String::from("b"), String::from("c")];
    println!("{}", ends(&v));
    println!("{}", last2([String::new(), String::new(), String::new()]));
    println!("{}", mids([String::new(), String::new(), String::new(), String::new()]));
}
