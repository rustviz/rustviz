fn main() {
    let mut s = String::from("a");
    for n in 0..4 {
        if n == 2 { continue; }
        if n == 1 {
            drop(s);
            s = String::from("b");
        }
        s = String::from("c");
    }
    println!("{s}");
}
