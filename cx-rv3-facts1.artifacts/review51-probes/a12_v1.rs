struct P { a: String, b: String, c: String }
fn main() {
    let p = P { a: String::from("a"), b: String::from("b"), c: String::from("c") };
    drop(p.a);
    if std::env::args().count() > 1 {
        drop(p.b);
    }
    println!("{}", p.c);
    let _r = &p.b;
}
