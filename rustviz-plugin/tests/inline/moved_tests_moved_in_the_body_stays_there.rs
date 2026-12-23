fn f(a: String, b: bool, c: bool) {
    if b && c {
        drop(a);
    } else {
        println!("{}", a);
    }
    println!("end");
}
