fn main() {
    let mut s = String::from("s");
    for n in 0..10 {
        if n == 3 {
            drop(s);
            s = String::new();
        }
        if n == 6 {
            s.push('x');
        }
    }
    println!("{}", s);
}
