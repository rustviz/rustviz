fn moved(flags: &[bool]) {
    let mut s = Some(String::from("a"));
    let t = String::from("b");
    loop {
        if flags.len() > 3 {
            drop(t);
            break;
        }
        s = None;
        println!("{:?} {}", s, t);
        return;
    }
    println!("{:?}", s);
}
