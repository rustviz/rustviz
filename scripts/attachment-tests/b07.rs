fn main() {
    let a = Box::new(String::from("a"));
    let pair = (a, String::from("b"));
    let (ref x, _) = pair;
    println!("{}", x);
    let (_, y) = pair;
    println!("{}", y);
}
