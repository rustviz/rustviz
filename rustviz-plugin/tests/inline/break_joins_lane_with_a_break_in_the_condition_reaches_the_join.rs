fn f(c: bool, n: u32, s: String) {
    loop {
        if c && (if n > 3 { break } else { s.len() > 1 }) {
            println!("yes {}", s);
        } else {
            println!("no {}", s);
        }
    }
    println!("{}", s);
}
