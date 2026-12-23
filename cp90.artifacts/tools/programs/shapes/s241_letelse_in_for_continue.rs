fn names_only(cells: Vec<Option<String>>) -> Vec<String> {
    let mut names = Vec::new();
    for cell in cells {
        let Some(name) = cell else {
            println!("empty");
            continue;
        };
        names.push(name);
    }
    println!("{} names", names.len());
    names
}
