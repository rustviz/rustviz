// combo: try_op + guard + nested_match: ? inside a match guard short-circuits the enclosing function while the matched value is still unmoved, dropping it cleanly
fn check(opt: Option<String>, gate: Option<bool>) -> Option<String> {
    match opt {
        Some(s) if gate? => Some(s),
        _ => None,
    }
}

fn main() {
    let _ = check(Some(String::from("hi")), None);
}
