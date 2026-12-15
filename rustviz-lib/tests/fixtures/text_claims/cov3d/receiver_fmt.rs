fn main() {
    let x = Some(String::from("yes"));
    println!("{x:?}");
    assert_eq!(x.as_deref(), Some("yes"));
}
