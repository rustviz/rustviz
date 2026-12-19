fn main() {
    let a = String::from("a");
    let b = String::from("b");
    let mut r = &b;
    for n in 0..10 {
        if n == 3 { r = &a; }
        if n == 6 { println!("{}", r); }
    }
}
