// shape: patterns: an or-pattern binding x through two different references (refused, #2027).
// Found by ver13b (probes/f07min/m1.rs).
fn describe(a: &Option<String>, b: &Option<String>) -> String {
    match (a, b) {
        (Some(x), None) | (None, Some(x)) => x.clone(),
        _ => String::new(),
    }
}
