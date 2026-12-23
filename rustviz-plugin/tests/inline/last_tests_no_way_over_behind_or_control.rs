fn f(a: bool, b: bool, s: String) {
    if a
        || b
    {
        drop(s);
    }
    println!("end");
}
