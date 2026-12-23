fn stop_early(n: u32) {
    let mut s = String::from("a");
    for i in 0..n {
        if i == 3 {
            break;
        }
        drop(s);
        s = String::from("b");
    }
    println!("{}", s);
}
