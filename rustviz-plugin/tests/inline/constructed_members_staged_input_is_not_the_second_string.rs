fn cat(a: String, b: String) -> String { a + &b }
fn f(a: String, b: Option<String>) -> Option<String> {
    Some(cat(a, b?))
}
