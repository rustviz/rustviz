struct P { h: String, n: i32 }
fn main() {
    let mut p = P { h: String::from("a"), n: 1 };
    if std::env::args().count() > 1 {
        drop(p.h);
    }
    p.h = String::from("b");
    println!("{} {}", p.h, p.n);
}
