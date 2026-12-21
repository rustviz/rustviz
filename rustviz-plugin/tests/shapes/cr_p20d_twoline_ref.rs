// shape: misc: a borrow written over two lines (`let r =` / `&s;`).
// Found by crtri (probes/src/p20d_twoline_ref.rs); class CR14.
fn main() {
    let s = String::from("a");
    let r =
        &s;
    println!("{}", r);
}
