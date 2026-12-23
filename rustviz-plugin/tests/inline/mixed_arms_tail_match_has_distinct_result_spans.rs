fn run(mut pair: (Option<String>, String), outer: bool) {
    if outer {
        match pair.0 { Some(word) => drop(word), None => () }
    }
    pair.1.push('!');
}
