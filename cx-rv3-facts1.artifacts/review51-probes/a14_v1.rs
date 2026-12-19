fn main() {
    let mut keep = Vec::new();
    let mut last: Option<&String> = None;
    for n in 0..10 {
        let s = String::from("x");
        if n > 3 {
            if n < 6 {
                keep.push(s);
                continue;
            }
        }
        println!("{}", s);
        last = Some(&s);
    }
    println!("{} {:?}", keep.len(), last);
}
