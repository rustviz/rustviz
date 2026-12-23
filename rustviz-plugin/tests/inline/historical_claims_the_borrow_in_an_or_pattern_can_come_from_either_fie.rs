fn f(mut pair: (Option<String>, Option<String>)) {
    match pair {
        (Some(ref mut s), None) | (None, Some(ref mut s)) => {
            s.push('!');
        }
        _ => {}
    }
}
