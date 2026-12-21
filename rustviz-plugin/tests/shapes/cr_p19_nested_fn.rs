// shape: misc: a fn item nested in main.
// Found by crtri (probes/src/p19_nested_fn.rs); class CR17.
fn main() {
    fn inner(s: String) -> String { s }
    let s = String::from("a");
    let t = inner(s);
    println!("{}", t);
}
