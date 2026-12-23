fn f(a: Option<String>, c: bool) {
    if let Some(x) = a && c {
        println!("{}", x);
        drop(x);
    } else {
        println!("no");
    }
}
