fn take(o: Option<String>) -> usize {
    match o {
        Some(s) if s.len() > 3 => {
            drop(s);
            0
        }
        Some(s) => s.len(),
        None => 1,
    }
}
