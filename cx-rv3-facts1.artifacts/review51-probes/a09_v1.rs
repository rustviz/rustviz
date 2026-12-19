struct P { a: String, b: String }
fn main() {
    let bx = Box::new(P { a: String::from("a"), b: String::from("b") });
    if std::env::args().count() > 1 {
        drop(bx.a);
    }
    println!("{}", bx.b);
    let _r = &bx.b;
}
