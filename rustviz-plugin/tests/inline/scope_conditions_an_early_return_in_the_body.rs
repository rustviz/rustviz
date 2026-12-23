fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? && c {
        if s.len()>1 { return None; }
        Some(s.len())
    } else {
        None
    }
}
