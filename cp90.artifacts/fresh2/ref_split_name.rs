fn first_name(full: &str) -> &str {
    match full.find(' ') {
        Some(position) => &full[..position],
        None => full,
    }
}

fn main() {
    let mut name = String::from("Grace Hopper");
    let first = first_name(&name);
    println!("Hello, {}!", first);

    name.clear();
    name.push_str("Alan");
    let first = first_name(&name);
    println!("Hello, {}!", first);
}
