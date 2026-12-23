fn main() {
    let mut keep = Vec::new();
    for n in 0..10 {
        let s = String::from("x");
        if n > 3 {
            if n < 6 {
                keep.push(s);
                continue;
            }
        }
        println!("{}", s);
    }
    println!("{}", keep.len());
}
