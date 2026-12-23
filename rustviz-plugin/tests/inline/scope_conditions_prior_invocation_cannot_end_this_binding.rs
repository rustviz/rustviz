macro_rules! check { ($x:expr) => { $x? }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    let _ = check!(b);
    if let Some(s) = a && check!(b) {
        Some(1)
    } else {
        None
    }
}
