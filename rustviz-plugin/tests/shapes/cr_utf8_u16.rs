// shape: shadowing: non-ASCII names of length 16 in a catch_unwind closure.
// Found by crtri (probes/src/utf8/u16.rs); class CR06.
fn main() {
    let séééééééééééééééé = String::from("a");
    let r = std::panic::catch_unwind(|| {
        let téééééééééééééééé = String::from("b");
        if téééééééééééééééé.len() > 10 { panic!("no"); }
        téééééééééééééééé.len()
    });
    println!("{:?} {}", r.is_ok(), séééééééééééééééé);
}
