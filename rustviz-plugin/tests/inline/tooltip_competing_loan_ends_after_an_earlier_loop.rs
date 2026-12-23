fn inspect(mut v: Vec<String>, mut s: String, stop: bool) {
    'outer: {
        for item in v.iter_mut() {
            if stop { break; }
        }
        if s.len() > 1 { break 'outer; }
        s = s.clone();
        if let Some(x) = v.first() && s.len() > 1 && let Some(y) = v.last() {
            drop(s);
        } else {
            drop(s);
        }
    }
}
