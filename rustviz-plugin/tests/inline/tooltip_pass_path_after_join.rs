fn main() {
    let mut s = String::from("a");
    for i in 0..3 {
        if i == 1 {
            drop(s);
            s = String::from("b");
        }
        s = String::from("c");
    }
    println!("{}", s);
}
