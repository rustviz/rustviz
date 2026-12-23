fn f(v: Vec<i32>, a: bool, b: bool, c: bool) {
    if a
        || b
        || c
    {
        drop(v);
    }
    println!("end");
}
