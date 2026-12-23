fn run(n: i32) {
    let s = String::from("s");
    let mut r = &s;
    println!("{r}");
    if n > 1 && { r = &s; n > 5 } {
        println!("{r}");
    }
    println!("{r}");
}
