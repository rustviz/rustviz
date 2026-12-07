// shape: patterns: let-else on an owned Option<String> parameter.
// Found by crtri (probes/src/p16_let_else.rs).
fn get(o: Option<String>) -> usize {
    let Some(s) = o else { return 0; };
    s.len()
}
fn main() {
    let n = get(Some(String::from("a")));
    println!("{}", n);
}
