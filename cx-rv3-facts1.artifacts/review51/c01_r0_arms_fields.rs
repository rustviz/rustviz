struct P { a: String, b: String }
fn main() {
    let p = P { a: String::from("a"), b: String::from("b") };
    let k = std::env::args().count();
    match k {
        0 => drop(p.a),
        1 => drop(p.b),
        _ => {}
    }
}
