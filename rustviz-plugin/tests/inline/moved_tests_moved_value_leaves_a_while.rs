fn f(mut a: Option<String>, c: bool) {
    while let Some(x) = a && c {
        println!("{}", x);
        a = None;
    }
    println!("end");
}
