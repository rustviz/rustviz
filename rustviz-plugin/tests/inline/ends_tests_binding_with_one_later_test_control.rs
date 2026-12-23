fn f(a: Option<String>, c: bool) {
    if let Some(x) = a && c {
        drop(x);
        println!("moved");
    }
    println!("end");
}
