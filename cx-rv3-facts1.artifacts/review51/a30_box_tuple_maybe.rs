fn main() {
    let b = Box::new((String::from("a"), String::from("b")));
    if std::env::args().count() > 1 {
        let (x, _) = *b;
        drop(x);
    }
    println!("{}", b.1);
}
