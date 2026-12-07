// shape: patterns: match (a, b) on two references binding both payloads.
// Found by ver13b (probes/f07min/m3.rs).
fn describe(a: &Option<String>, b: &Option<String>) -> String {
    match (a, b) {
        (Some(x), Some(y)) => format!("{x}+{y}"),
        _ => String::new(),
    }
}
