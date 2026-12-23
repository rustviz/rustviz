macro_rules! check { ($x:expr) => { { if $x.is_none() { return None; } $x? } }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
