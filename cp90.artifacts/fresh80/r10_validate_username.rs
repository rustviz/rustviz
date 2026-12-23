fn validate(name: String) -> Result<String, String> {
    if name.is_empty() {
        return Err(String::from("the name is empty"));
    }
    if name.len() > 12 {
        return Err(format!("{} is too long", name));
    }
    Ok(name.to_lowercase())
}

fn main() {
    let typed = String::from("SunnyDay");
    match validate(typed) {
        Ok(name) => println!("Welcome, {}", name),
        Err(reason) => println!("Rejected: {}", reason),
    }
}
