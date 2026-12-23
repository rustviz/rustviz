fn shared(names: Vec<String>) -> usize {
    if let Some(name) = names.first()
        && let Some(c) = name.chars().next()
        && c == 'a'
    {
        println!("{name}");
    } else {
        println!("none");
    }
    names.len()
}
