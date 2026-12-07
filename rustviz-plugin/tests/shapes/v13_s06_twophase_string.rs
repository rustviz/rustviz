// shape: two-phase: s.push_str(&s.clone()) and s.truncate(s.len() - 1).
// Found by ver13 (probes/shapes/s06_twophase_string.rs); class CR12.
fn main() {
    let mut s = String::from("ab");
    s.push_str(&s.clone());
    s.truncate(s.len() - 1);
    println!("{s}");
}
