fn f(v: Vec<String>, later: Option<String>) {
    for word in v {
        if word.is_empty() { return; }
    }
    if let Some(name) = later {
        drop(name);
    }
}
