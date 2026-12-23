fn pick_nonempty(pair: (Option<Box<String>>, Option<Box<String>>)) -> Option<Box<String>> {
    match pair {
        (Some(b), None) | (None, Some(b)) if !b.is_empty() => Some(b),
        (Some(a), Some(_)) if !a.is_empty() => Some(a),
        _ => None,
    }
}
