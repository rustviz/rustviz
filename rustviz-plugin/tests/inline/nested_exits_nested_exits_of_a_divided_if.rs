fn nested(a: bool, b: bool) -> usize {
    let s = String::from("hi");
    let mut n = 0;
    loop {
        n += s.len();
        if a {
            println!("{}", s);
            if b {
                println!("b {}", s);
                break;
            } else {
                println!("c {}", s);
                break;
            }
        }
        if n > 9 {
            break;
        }
    }
    drop(s);
    n
}
