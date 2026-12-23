fn f(a: Option<String>, c: bool) {
    if let Some(x) = a && c {
        println!("{}", x);
    } else {
        println!("no");
    }
    println!("end");
}
