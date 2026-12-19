fn main() {
    let mut s = String::from("a");
    if std::env::args().count() > 1 {
        drop(s);
    }
    s = String::from("b");
    println!("{}", s);
}
