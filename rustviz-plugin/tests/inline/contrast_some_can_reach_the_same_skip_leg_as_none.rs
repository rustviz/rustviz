pub fn f(a: Option<String>, b: Option<String>) -> usize {
    if let Some(x) = a && let Some(y) = &b && x.len() > y.len() {
        return x.len();
    }
    b.map(|s| s.len()).unwrap_or(0)
}
