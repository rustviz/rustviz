fn main() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let c = String::from("c");
    let d = String::from("d");
    (a, b) = (c, d);
    println!("{} {}", a, b);
}
