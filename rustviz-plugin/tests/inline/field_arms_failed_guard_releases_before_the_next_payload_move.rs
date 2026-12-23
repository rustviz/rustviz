// combo: option_box + guard + or_pat: matching a pair of Option<Box<String>> with an or-pattern and guard borrows the inner Box in the guard before moving
fn pick_nonempty(pair: (Option<Box<String>>, Option<Box<String>>)) -> Option<Box<String>> {
    match pair {
        (Some(b), None) | (None, Some(b)) if !b.is_empty() => Some(b),
        (Some(a), Some(_)) if !a.is_empty() => Some(a),
        _ => None,
    }
}

fn main() {
    let _ = pick_nonempty((None, Some(Box::new(String::from("ok")))));
}
