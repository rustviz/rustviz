fn pair(a: (Option<Option<String>>, Option<Option<String>>), b: Option<String>) -> usize {
    if let (Some(x), None) | (None, Some(x)) = a && let Some(y) = b {
        y.len()
    } else {
        b.map_or(0, |s| s.len())
    }
}
