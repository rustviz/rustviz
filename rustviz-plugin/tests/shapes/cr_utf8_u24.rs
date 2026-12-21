// shape: shadowing: non-ASCII names of length 24 in a catch_unwind closure.
// Found by crtri (probes/src/utf8/u24.rs); class CR06.
fn main() {
    let séééééééééééééééééééééééé = String::from("a");
    let r = std::panic::catch_unwind(|| {
        let téééééééééééééééééééééééé = String::from("b");
        if téééééééééééééééééééééééé.len() > 10 { panic!("no"); }
        téééééééééééééééééééééééé.len()
    });
    println!("{:?} {}", r.is_ok(), séééééééééééééééééééééééé);
}
