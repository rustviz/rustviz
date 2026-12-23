fn f(a: Option<String>, c: bool, k: bool) {
    if let Some(x) = a && c && k {
        drop(x);
    }
    let y = 0;
}
