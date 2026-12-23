fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    let s: String;
    if let Some(t) = a && b? {
        s = t;
        Some(s.len())
    } else {
        None
    }
}
