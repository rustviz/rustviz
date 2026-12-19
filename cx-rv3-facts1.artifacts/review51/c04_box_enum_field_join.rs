enum E { A(String, String) }
fn main() {
    let b = Box::new(E::A(String::from("a"), String::from("b")));
    let k = std::env::args().count();
    if k > 1 {
        let E::A(x, _) = *b;
        drop(x);
    } else {
        let E::A(_, y) = *b;
        drop(y);
    }
    println!("end");
}
