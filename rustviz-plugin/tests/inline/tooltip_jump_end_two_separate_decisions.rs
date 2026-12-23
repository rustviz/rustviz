fn main() {
    let mut v = Vec::new();
    for n in 0..10 {
        let s = String::from("x");
        if n == 3 {
            v.push(s);
            continue;
        }
        if n == 6 {
            drop(s);
            break;
        }
        println!("{}", s);
    }
    println!("{}", v.len());
}
