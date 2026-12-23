fn guarded(x: Option<&String>) -> usize {
    match x {
        Some(s) if !s.is_empty() => s.len(),
        _ => 0,
    }
}
