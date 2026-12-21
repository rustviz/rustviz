// shape: closures: an FnOnce closure next to an Fn closure.
// Found by ver13 (probes/shapes/s26_fnonce_vs_fn.rs).
fn main() {
    let s = String::from("hi");
    let len = move || s.len();
    let a = len();
    let b = len();
    let t = String::from("bye");
    let consume = move || t;
    let back = consume();
    println!("{a} {b} {back}");
}
