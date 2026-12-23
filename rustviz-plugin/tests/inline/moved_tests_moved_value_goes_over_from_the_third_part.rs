fn f(a: Option<String>, b: Option<String>) {
    if let Some(x) = a
        && !x.is_empty()
        && let Some(y) = b
        && x != y {
        drop((x, y));
    } else {
        println!("no");
    }
}
