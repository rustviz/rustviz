// shape: closures: a closure inside a closure, then a move closure returning the capture.
// Found by crtri (probes/src/p05_nested_closure.rs).
fn main() {
    let s = String::from("hi");
    let f = || {
        let g = || s.len();
        g() + 1
    };
    let n = f();
    let h = move || s;
    let t = h();
    println!("{} {}", n, t);
}
