fn initials(name: &str) -> Option<String> {
    let mut letters = String::new();
    for part in name.split(' ') {
        let first = part.chars().next()?;
        letters.push(first.to_ascii_uppercase());
        letters.push('.');
    }
    Some(letters)
}

fn main() {
    let name = String::from("marie curie");
    match initials(&name) {
        Some(short) => println!("{} is short for {}", short, name),
        None => println!("'{}' has an empty part", name),
    }
    let missing = initials("");
    println!("{:?}", missing);
}
