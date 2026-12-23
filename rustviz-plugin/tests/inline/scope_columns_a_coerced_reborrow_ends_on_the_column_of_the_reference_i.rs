fn main() {
    let c = String::from("c");
    let gx = &c;
    let s: &str = &gx;
    println!("{}", s);
}
