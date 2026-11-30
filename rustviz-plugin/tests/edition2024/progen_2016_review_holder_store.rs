fn main() {
    let a = String::from("first");
    let s = String::from("second");
    let mut refs = vec![&a]; refs.push(&s); println!("{refs:?}");
}
