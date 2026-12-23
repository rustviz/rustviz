fn f(a: Option<String>, c: bool, d: bool) {
    if let Some(x) = a && c {
        if d { drop(x); }
        println!("yes");
    } else {
        println!("no");
    }
}
