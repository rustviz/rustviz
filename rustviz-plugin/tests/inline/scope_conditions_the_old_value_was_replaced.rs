pub fn f(mut o: Option<String>) -> usize {
    o = Some(String::new());
    match o {
        Some(s) => s.len(),
        None => 0,
    }
}
