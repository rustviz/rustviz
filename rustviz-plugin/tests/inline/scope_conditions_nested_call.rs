macro_rules! inner { ($x:expr) => { $x? }; }
macro_rules! check { ($x:expr) => { inner!($x) }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(1)
    } else {
        None
    }
}
