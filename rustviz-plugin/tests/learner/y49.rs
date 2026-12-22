fn main() {
    let mut s = String::from("a b");
    let split = s.len() > 2;
    let word = if split { s.split(' ').next() } else { None };
    println!("{:?}", word);
    s.clear();
    println!("{s}");
}
