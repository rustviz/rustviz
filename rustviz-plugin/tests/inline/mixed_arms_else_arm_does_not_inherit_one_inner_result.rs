fn run(mut pair: (String, Option<String>), outer: bool) {
    if outer {
        pair.0.push('?');
    } else {
        if let Some(s) = pair.1 { drop(s); }
    }
    pair.0.push('!');
}
