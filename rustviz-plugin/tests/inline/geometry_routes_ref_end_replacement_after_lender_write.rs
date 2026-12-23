fn after() {
    let mut x = 8;
    let y = 9;
    let mut c = &x;
    if y > 5 {
        x = 2;
        c = &y;
    }
    println!("{}", c);
}
