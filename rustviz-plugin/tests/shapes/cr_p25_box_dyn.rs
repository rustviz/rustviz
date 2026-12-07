// shape: closures: a move closure boxed as Box<dyn Fn>.
// Found by crtri (probes/src/p25_box_dyn.rs).
fn main() {
    let s = String::from("a");
    let f: Box<dyn Fn() -> usize> = Box::new(move || s.len());
    let n = f();
    println!("{}", n);
}
