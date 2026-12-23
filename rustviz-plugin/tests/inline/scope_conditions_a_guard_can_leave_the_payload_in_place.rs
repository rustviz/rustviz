pub fn f(o: Option<String>) -> usize {
    match o {
        Some(s) if s.is_empty() => s.len(),
        _ => 0,
    }
}
