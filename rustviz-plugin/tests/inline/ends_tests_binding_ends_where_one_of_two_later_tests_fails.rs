fn f(a: Option<String>, c: bool, d: bool) {
    if let Some(x) = a && c && d {
        drop(x);
        println!("moved");
    }
    println!("end");
}
