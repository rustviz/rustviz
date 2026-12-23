struct User {
    name: String,
    age: u8,
}

fn parse_user(line: &str) -> Option<User> {
    let (name, age) = line.split_once(',')?;
    let name = name.to_string();
    let age = age.parse().ok()?;
    Some(User { name, age })
}
