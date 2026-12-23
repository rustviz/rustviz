fn write(o: Option<String>) {
    let f = String::new();
    let mut t = &f;
    if let Some(x) = &o { t = x; }
    println!("{}", t);
}
fn main() {}
