fn f(a: Option<String>) {
    if let Some(x) = a {
        println!("{}", x);
    } else {
        println!("no");
    }
    println!("end");
}
