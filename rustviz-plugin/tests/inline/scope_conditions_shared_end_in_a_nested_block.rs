fn both(o: Option<String>, n: Option<usize>, run: bool) -> Option<usize> {
    if run {
        let entry = o?;
        let count = n?;
        let _ = entry.len() + count;
    }
    Some(0)
}
