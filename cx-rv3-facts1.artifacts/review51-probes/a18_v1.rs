fn main() {
    let s = String::from("abc");
    let r = &s;
    assert!(r.len() > 1, "too short: {}", s);
    assert_eq!(s.len(), 3);
    let t = s;
    println!("{}", s);
    println!("{}", t);
}
