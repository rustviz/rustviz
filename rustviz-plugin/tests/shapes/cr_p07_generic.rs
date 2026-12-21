// shape: traits: a generic fn with a Clone bound returning a tuple.
// Found by crtri (probes/src/p07_generic.rs).
fn keep<T: Clone>(x: T) -> (T, T) {
    let y = x.clone();
    (x, y)
}
fn main() {
    let s = String::from("a");
    let p = keep(s);
    let q = keep(5);
    println!("{:?} {:?}", p, q);
}
