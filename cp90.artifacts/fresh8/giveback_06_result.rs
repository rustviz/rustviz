fn check_password(password: String) -> Result<String, String> {
    if password.len() < 8 {
        return Err(password);
    }
    Ok(password)
}

fn main() {
    let candidates = vec![String::from("secret"), String::from("correct horse")];
    let mut accepted = Vec::new();

    for candidate in candidates {
        match check_password(candidate) {
            Ok(password) => accepted.push(password),
            Err(password) => println!("'{}' is too short", password),
        }
    }
    println!("accepted: {:?}", accepted);
}
