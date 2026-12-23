// combo: guard + or_pat: a guard attached to an or-pattern borrows the bound variable on each alternative before any move in the arm body
fn pick_pair(pair: (Option<String>, Option<String>), min: usize) -> String {
    match pair {
        (Some(s), None) | (None, Some(s)) if s.len() >= min => s,
        (Some(a), Some(b)) => format!("{a}+{b}"),
        _ => String::new(),
    }
}

fn main() {
    let _ = pick_pair((Some(String::from("hi")), None), 5);
}
