pub fn f(x: Option<String>) -> usize {
    let o = x;
    match o {
        Some(s) => s.len(),
        None => 0,
    }
}
