fn f(c: bool, n: u32, s: String) {
    if c
        && (if s.len() > 3 {
            n < 5
        } else {
            s.is_empty()
        })
    {
        println!("empty");
    }
    println!("{s}");
}
