// shape: shadowing: the same local name s in three functions.
// Found by crtri (probes/src/p24_same_name_two_fns.rs); class CR61.
fn f(s: String) -> usize { let n = s.len(); n }
fn g() -> String { let s = String::from("x"); s }
fn main() {
    let s = g();
    let n = f(s);
    println!("{}", n);
}
