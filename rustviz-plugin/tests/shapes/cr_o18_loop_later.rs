// shape: loops: a reference repointed at the bottom of a loop and read at its top.
// Found by crtri (probes/src/o18_loop_later.rs); class CR50.
fn main() {
    let a = String::from("a");
    let b = String::from("b");
    let mut r = &a;
    for i in 0..2 {
        println!("{}", r);
        if i == 0 { r = &b; }
    }
}
