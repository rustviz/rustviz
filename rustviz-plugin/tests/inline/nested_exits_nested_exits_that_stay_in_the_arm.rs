fn stays(a: bool, x: bool, y: bool) -> usize {
    let s = String::from("hi");
    let mut n = 0;
    loop {
        n += s.len();
        if a {
            println!("{}", s);
            'b: {
                if x {
                    println!("x {}", s);
                    break 'b;
                }
                if y {
                    println!("y {}", s);
                    return 1;
                } else {
                    println!("z");
                    return 2;
                }
            }
            println!("on {}", s);
        }
        if n > 9 {
            break;
        }
    }
    drop(s);
    n
}
