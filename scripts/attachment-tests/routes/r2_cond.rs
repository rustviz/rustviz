fn make() -> Option<String> { Some(String::from("a")) }
fn main() {
    if std::env::args().len() == 3 { return }
    let n = match make().as_deref() { Some(x) => x.len(), None => 0 };
    println!("{}", n);
}
