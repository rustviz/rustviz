fn folded(names: Vec<String>) -> String {
    let mut all = String::new();
    for name in names {
        all = all + &name;
    }
    all
}
