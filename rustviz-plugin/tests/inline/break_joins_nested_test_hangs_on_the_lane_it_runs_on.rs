fn f(c: bool, s: String) {
    loop {
        if c
            && (if s.len() > 3 {
                break;
            } else {
                s.is_empty()
            })
        {
            println!("empty");
        }
    }
    println!("{s}");
}
