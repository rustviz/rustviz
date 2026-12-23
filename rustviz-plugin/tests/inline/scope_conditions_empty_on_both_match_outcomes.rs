pub fn f(o: Option<String>) -> usize {
    match o {
        Some(s) => s.len(),
        None => 0,
    }
}
