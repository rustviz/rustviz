fn combine(a: (Option<String>, Option<String>), b: Option<String>) -> usize {
    if let (Some(x), None) | (None, Some(x)) = a && let Some(y) = b {
        x.len() + y.len()
    } else {
        0
    }
}
