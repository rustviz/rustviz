fn apply(s: String, n: usize) -> String { s }
fn f(a: String, b: Option<usize>) -> Option<String> {
    Some(apply(a, b?))
}
