fn plain(o: Option<String>) -> usize {
    match o {
        Some(ref s) => s.len(),
        None => 0,
    }
}
