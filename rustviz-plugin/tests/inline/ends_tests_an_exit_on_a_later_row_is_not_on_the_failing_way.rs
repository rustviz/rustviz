fn f(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<String> {
    if let Some(s) = a
        && !s.is_empty()
        && b? && c?
        && s.len() > 3
    {
        return Some(s);
    }
    None
}
