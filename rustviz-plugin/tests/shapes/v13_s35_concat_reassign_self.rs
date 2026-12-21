// shape: strings: s = s + "x" self-reassignment through Add.
// Found by ver13 (probes/shapes/s35_concat_reassign_self.rs).
fn main() {
    let mut s1 = String::from("a");
    let s2 = String::from("b");
    s1 = s1 + &s2;
    s1 += &s2;
    println!("{s1} {s2}");
}
