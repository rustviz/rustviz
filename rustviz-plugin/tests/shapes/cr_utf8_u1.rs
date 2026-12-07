// shape: shadowing: non-ASCII names of length 1 in a catch_unwind closure.
// Found by crtri (probes/src/utf8/u1.rs); class CR06.
fn main() {
    let sé = String::from("a");
    let r = std::panic::catch_unwind(|| {
        let té = String::from("b");
        if té.len() > 10 { panic!("no"); }
        té.len()
    });
    println!("{:?} {}", r.is_ok(), sé);
}
