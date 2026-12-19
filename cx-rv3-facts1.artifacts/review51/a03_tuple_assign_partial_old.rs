fn main() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let c = String::from("c");
    drop(a);
    (a, b) = (c, String::from("x"));
    println!("{} {}", a, b);
}
