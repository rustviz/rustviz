struct P { a: String, b: String }
fn f(k: u8) {
    let p = P { a: String::from("a"), b: String::from("b") };
    match k {
        0 => drop(p.a),
        _ => drop(p.b),
    }
}
fn main() { f(1); }
