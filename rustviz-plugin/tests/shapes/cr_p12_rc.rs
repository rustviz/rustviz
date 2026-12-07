// shape: smart pointers: Rc::clone then drop of the first Rc while the clone lives.
// Found by crtri (probes/src/p12_rc.rs); class CR21.
use std::rc::Rc;
fn main() {
    let a = Rc::new(String::from("a"));
    let b = Rc::clone(&a);
    drop(a);
    println!("{}", b);
}
