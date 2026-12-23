fn f(a: Option<String>, b: bool, c: bool) {
    if let Some(s) = a
        && s.len() > 2
        && b
        && !s.is_empty()
        && c
    {
        drop(s);
    }
    println!("end");
}
