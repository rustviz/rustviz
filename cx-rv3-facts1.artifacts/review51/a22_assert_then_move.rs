fn main() {
    let v = vec![String::from("a")];
    let first = &v[0];
    assert!(!first.is_empty());
    let w = v;
    println!("{}", w.len());
}
