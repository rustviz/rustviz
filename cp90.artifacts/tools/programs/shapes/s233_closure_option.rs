fn choose(names: Vec<String>, limit: usize) -> Option<String> {
    let found = names.into_iter().find(|name| {
        if name.is_empty() {
            return false;
        }
        name.len() < limit
    });
    println!("{found:?}");
    found
}
