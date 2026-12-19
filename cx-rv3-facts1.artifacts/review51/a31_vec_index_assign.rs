fn main() {
    let mut v = vec![String::from("a"), String::from("b")];
    v[0] = String::from("c");
    let r = &mut v[1];
    *r = String::from("d");
    println!("{:?}", v);
}
