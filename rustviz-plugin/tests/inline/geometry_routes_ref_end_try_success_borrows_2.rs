fn test(mut a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = &mut a && b? {
        s.push('x');
        Some(s.len())
    } else {
        None
    }
}
