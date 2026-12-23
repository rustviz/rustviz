// nested_match_inside_guard_expr
fn select(pair: (Option<String>, Option<String>)) -> String {
    match pair {
        (Some(a), Some(b)) if match b.as_str() { "skip" => false, _ => !a.is_empty() } => a,
        (Some(a), _) => a,
        (_, Some(b)) => b,
        (None, None) => String::new(),
    }
}

fn main() {
    let _ = select((Some(String::from("x")), Some(String::from("skip"))));
}
