fn long_names(names: Vec<String>) -> Vec<String> {
    let mut result = Vec::new();
    for name in names {
        if name.len() < 4 {
            println!("skip {name}");
            continue;
        }
        result.push(name);
    }
    result
}
