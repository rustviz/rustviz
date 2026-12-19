fn main() {
    let mut o: Option<Box<String>> = Some(Box::new(String::from("a")));
    if let Some(b) = o.take() {
        let s = *b;
        println!("{}", s);
    }
    o = Some(Box::new(String::from("b")));
    println!("{:?}", o);
}
