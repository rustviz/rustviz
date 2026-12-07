// shape: patterns: a by-value or-pattern (Some(x), None) | (None, Some(x)).
// Found by ver13b (probes/f07min/m4.rs); class NC1.
fn describe(a: Option<String>, b: Option<String>) -> String {
    match (a, b) {
        (Some(x), None) | (None, Some(x)) => x,
        _ => String::new(),
    }
}
