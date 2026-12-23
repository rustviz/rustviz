fn f(a: Option<String>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a
        && b?
    {
        Some(s)
    } else {
        None
    }
}
