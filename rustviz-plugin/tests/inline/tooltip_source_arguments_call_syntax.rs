fn main() {
    let mut v = Vec::new();
    v.insert(0, String::from("a"));
    Vec::insert(&mut v, 1, String::from("b"));
    let last = String::from("c");
    v.insert(2, last);
    println!("{v:?}");
}
