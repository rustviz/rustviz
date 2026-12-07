// shape: shadowing: non-ASCII names of length 8 in a catch_unwind closure.
// Found by crtri (probes/src/utf8/u8.rs); class CR06.
fn main() {
    let séééééééé = String::from("a");
    let r = std::panic::catch_unwind(|| {
        let téééééééé = String::from("b");
        if téééééééé.len() > 10 { panic!("no"); }
        téééééééé.len()
    });
    println!("{:?} {}", r.is_ok(), séééééééé);
}
