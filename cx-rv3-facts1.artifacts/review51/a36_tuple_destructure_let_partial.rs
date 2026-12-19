fn main() {
    let t = (String::from("a"), String::from("b"));
    let (x, _) = t;
    println!("{} {}", x, t.1);
}
