fn split_name(full: &str) -> (&str, &str) {
    match full.find(' ') {
        Some(space) => (&full[..space], &full[space + 1..]),
        None => (full, ""),
    }
}

fn main() {
    let mut full = String::from("Grace Hopper");
    let (given, family) = split_name(&full);
    println!("given: {given}");
    if family.is_empty() {
        println!("no family name");
    } else {
        println!("family: {family}");
    }
    full.push_str(", PhD");
    println!("{full}");
}
