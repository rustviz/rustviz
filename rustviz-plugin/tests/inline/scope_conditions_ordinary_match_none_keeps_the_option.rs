fn f(o: Option<String>) {
    match o {
        None => return,
        Some(ref s) => { let n = s.len(); }
    }
}
