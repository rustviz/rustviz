// shape: closures: catch_unwind around a closure that may panic.
// Found by crtri (probes/src/p10_unwind.rs); class CR28.
fn main() {
    let s = String::from("a");
    let r = std::panic::catch_unwind(|| {
        let t = String::from("b");
        if t.len() > 10 { panic!("no"); }
        t.len()
    });
    println!("{:?} {}", r.is_ok(), s);
}
