fn main() {
    let mut s = String::from("a");
    let v = vec![s.as_str()];
    println!("{v:?}");
    for _ in 0..2 {
        s = String::from("b");
    }
    println!("{s}");
}
