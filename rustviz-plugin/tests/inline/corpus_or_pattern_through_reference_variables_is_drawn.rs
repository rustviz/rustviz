fn main() {
    let a = Some(String::from("a"));
    let b = Some(String::from("b"));
    let (r1, r2) = (&a, &b);
    match (r1, r2) {
        (Some(x), _) | (_, Some(x)) => println!("{}", x),
        _ => {}
    }
}
