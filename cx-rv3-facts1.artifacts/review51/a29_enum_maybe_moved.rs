enum E { A(String, String), B }
fn main() {
    let e = E::A(String::from("a"), String::from("b"));
    let k = std::env::args().count();
    if k > 1 {
        if let E::A(x, _) = e { drop(x); }
    }
    println!("end");
}
