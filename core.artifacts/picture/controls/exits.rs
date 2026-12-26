//! The move of p.1 and the drop of p.1 are on opposite paths.
fn split(p: (Option<i32>, String)) {
    let (Some(_), s) = p else { return };
    drop(s);
}

// The old value really is dropped on the path that continues too.
fn replace(mut s: String, t: String, stop: bool) {
    if stop { return } else { s = t; }
    drop(s);
}

fn loop_end(mut p: (String, Option<String>)) {
    loop {
        let (s, Some(t)) = p else { break };
        p = (t, Some(s));
        if p.0.is_empty() { return; }
    }
}
