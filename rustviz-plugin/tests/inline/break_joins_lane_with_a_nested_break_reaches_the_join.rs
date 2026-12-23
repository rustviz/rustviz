fn f(c: bool, n: u32, s: String) {
    loop {
        if c {
            if n > 3 {
                break;
            } else {
                println!("{s}");
            }
            println!("yes {}", s);
        } else {
            println!("no {}", s);
        }
        println!("next");
    }
    println!("{}", s);
}
