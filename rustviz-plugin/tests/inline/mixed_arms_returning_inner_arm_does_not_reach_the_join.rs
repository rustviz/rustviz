fn run(mut pair: (Option<String>, String), outer: bool) {
    if outer {
        if let Some(s) = pair.0 { drop(s); } else { return; }
    }
    pair.1.push('!');
}
