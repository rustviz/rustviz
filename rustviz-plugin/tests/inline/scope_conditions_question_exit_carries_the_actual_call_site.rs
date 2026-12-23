macro_rules! require { ($x:expr) => { $x? }; }
fn test(a: Option<String>, ready: Option<bool>) -> Option<usize> {
    if let Some(s) = a && require!(ready) {
        Some(1)
    } else {
        None
    }
}
