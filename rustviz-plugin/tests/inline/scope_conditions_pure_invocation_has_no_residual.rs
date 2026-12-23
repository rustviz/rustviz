macro_rules! check { ($x:expr) => { $x.unwrap_or(false) }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(1)
    } else {
        None
    }
}
