fn matching(names: &[String], query: &str) -> Vec<String> {
    names
        .iter()
        .filter(|name| name.contains(query))
        .map(|name| name.to_uppercase())
        .collect()
}

fn main() {
    let mut names = vec![
        String::from("maria"),
        String::from("marco"),
        String::from("lena"),
    ];
    let query = String::from("mar");

    let found = matching(&names, &query);
    println!("Found: {:?}", found);

    names.retain(|name| !name.starts_with(&query));
    println!("Without '{}': {:?}", query, names);
}
