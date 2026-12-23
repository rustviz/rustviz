macro_rules! check { ($x:expr) => { $x? }; }
fn test(a: Option<String>, b: Option<String>) -> Option<usize> {
    if let Some(s) = a && check!(b).is_empty() {
        Some(s.len())
    } else {
        None
    }
}
