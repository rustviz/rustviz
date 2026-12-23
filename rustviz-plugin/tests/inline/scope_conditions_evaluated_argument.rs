macro_rules! check { ($x:expr) => { $x? }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b.or(Some(false))) {
        Some(1)
    } else {
        None
    }
}
