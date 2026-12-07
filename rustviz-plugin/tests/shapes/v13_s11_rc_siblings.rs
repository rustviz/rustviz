// shape: smart pointers: Rc::clone in both arms of an if/else.
// Found by ver13 (probes/shapes/s11_rc_siblings.rs); class CR21.
use std::rc::Rc;

fn main() {
    let a = Rc::new(String::from("shared"));
    let flag = a.len() > 3;
    if flag {
        let b = Rc::clone(&a);
        println!("{b}");
    } else {
        let c = Rc::clone(&a);
        println!("{c}");
    }
    println!("{}", Rc::strong_count(&a));
}
