// shape: misc: a user macro_rules! that uses a variable (refused, #137).
// Found by crtri (probes/src/p09_user_macro.rs).
macro_rules! consume {
    ($e:expr) => { { let t = $e; t.len() } };
}
fn main() {
    let s = String::from("abc");
    let n = consume!(s);
    println!("{}", n);
}
