struct P { a: String, b: String, c: String }
fn main() {
    let p = P { a: String::from("a"), b: String::from("b"), c: String::from("c") };
    if std::env::args().count() > 1 {
        drop(p.a);
    } else {
        drop(p.b);
    }
    println!("{}", p.c);
}
