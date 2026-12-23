fn chain(o: Option<String>) {
    if let Some(x) = &o && x.len() > 1 {
    } else {
        println!("{:?}", o);
    }
    println!("{:?}", o);
}
