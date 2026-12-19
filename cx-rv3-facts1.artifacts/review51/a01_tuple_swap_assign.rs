fn main() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    (a, b) = (b, a);
    println!("{} {}", a, b);
}
