fn main() {
    let mut b = Box::new(String::from("a"));
    *b = String::from("b");
    let s = *b;
    *b = String::from("c");
    println!("{} {}", s, b);
}
