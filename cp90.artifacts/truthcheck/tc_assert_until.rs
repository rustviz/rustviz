fn main() {
    let s = String::from("hi");
    let r = &s;
    assert_eq!(r.len(), 2);
    println!("{r}");
}
