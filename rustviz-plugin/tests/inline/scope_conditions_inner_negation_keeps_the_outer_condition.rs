fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? {
        if !c { drop(s); }
        Some(1)
    } else {
        None
    }
}
