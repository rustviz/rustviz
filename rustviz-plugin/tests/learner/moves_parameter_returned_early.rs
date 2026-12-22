fn label(name: String, short: bool) -> String {
    if name.is_empty() {
        return String::from("nobody");
    }
    if short {
        return name;
    }
    let mut full = String::from("Name: ");
    full.push_str(&name);
    full
}

fn main() {
    let name = String::from("Ferris");
    let tag = label(name, false);
    println!("{tag}");
}
