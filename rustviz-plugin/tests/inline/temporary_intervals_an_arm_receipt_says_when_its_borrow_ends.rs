fn short(o: Option<String>, other: String) {
    let r = match &o { Some(x) => x, None => &other };
    println!("{}", r);
}
fn nested(o: Option<String>, other: String, n: Result<i32, ()>, c: bool) {
    if c {
        let Ok(k) = n else { return };
        let r = match &o { Some(y) => y, None => &other };
        println!("{}", r);
    }
}
