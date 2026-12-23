fn f(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(x) = a && b? && c {
        Some(x.len())
    } else {
        None
    }
}
