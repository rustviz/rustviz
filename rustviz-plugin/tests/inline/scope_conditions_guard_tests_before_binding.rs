fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    match a {
        Some(s) if b? => Some(s.len()),
        _ => None,
    }
}
