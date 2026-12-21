// clos1: a closure's body is drawn inline, where it is written. `t` is
// made and dropped by f's code: its column has a line only on f's rows
// (L7-L9), in the frame that says the code runs when f is called (L10, L11).
fn main() {
    let s = String::from("hi");
    let f = || {
        let t = String::from("x");
        println!("{} {}", s, t);
    };
    f();
    f();
}
