// shape: closures: closures capturing a field by reference and by move.
// Found by crtri (probes/src/n27_closure_capture.rs); class CR43.
struct P { a: String, b: String }
fn main() {
    let p = P { a: String::from("a"), b: String::from("b") };
    let f = || p.a.len();
    let n = f();
    let g = move || p.b;
    let m = g();
    println!("{} {}", n, m);
}
