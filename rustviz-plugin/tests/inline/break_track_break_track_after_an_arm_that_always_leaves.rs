fn inner(a: bool, b: bool) -> usize {
    let s = String::from("hi");
    let mut n = 0;
    loop {
        n += s.len();
        if a {
            println!("{}", s);
            if b {
                println!("b");
                break;
            } else {
                break;
            }
        }
        if n > 9 {
            println!("{}", s);
            break;
        }
    }
    drop(s);
    n
}
