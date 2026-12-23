fn chain(o: Option<String>) {
    if let Some(x) = &o {
        println!("{}", x);
    } else {
        println!("no");
    }
    println!("{:?}", o);
}
