struct P { a: String, b: String }
fn f(k: u8) {
    let p = P { a: String::new(), b: String::new() };
    match k {
        0 => drop(p.a),
        1 => drop(p),
        _ => println!("{}", p.b),
    }
}
fn main() { f(1); }
