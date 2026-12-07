// shape: shadowing: non-ASCII names, a closure under catch_unwind, then a shadowing clone (CR06 UTF-8 cut, CR11).
// Found by crtri (probes/src/n06_utf8.rs); class CR11.
fn main() {
    let ééééééééé = String::from("ü");
    let r = std::panic::catch_unwind(|| {
        let ñññññññññ = String::from("ö");
        if ñññññññññ.len() > 10 { panic!("no"); }
        ñññññññññ.len()
    });
    let ééééééééé = ééééééééé.clone();
    println!("{:?} {} {}", r.is_ok(), ééééééééé, 1);
}
