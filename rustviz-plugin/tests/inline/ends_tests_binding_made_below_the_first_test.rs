fn f(a: Option<String>, c: bool, d: bool) {
    if c
        && let Some(x) = a
        && d
    {
        drop(x);
        println!("yes");
    }
    println!("end");
}
