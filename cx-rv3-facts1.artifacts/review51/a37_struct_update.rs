struct P { a: String, b: String }
fn main() {
    let p = P { a: String::from("a"), b: String::from("b") };
    let q = P { a: String::from("c"), ..p };
    println!("{} {}", p.a, q.b);
}
