fn collect_until(mut names: Vec<String>, stop: &str) -> Vec<String> {
    let mut kept = Vec::new();
    while let Some(name) = names.pop() {
        if name == stop {
            break;
        }
        kept.push(name);
    }
    kept
}
