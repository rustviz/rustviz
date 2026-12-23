fn run(n: i32) {
    let s = String::from("s");
    let r = &s;
    if r.len() > 1 && n > 5 {
        println!("{r}");
    }
    println!("{r}");
}
