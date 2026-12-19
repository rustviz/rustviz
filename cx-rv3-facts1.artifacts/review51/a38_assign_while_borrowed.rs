fn main() {
    let mut s = String::from("a");
    let r = &s;
    println!("{}", r);
    s = String::from("b");
    let r2 = &s;
    println!("{}", r2);
}
