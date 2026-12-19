fn len_of(s: &str) -> usize { s.len() }
fn main() {
    let s = String::from("a");
    let n = len_of(&s);
    let v = vec![String::from("x")];
    let first = &v[0];
    println!("{} {}", n, first);
}
