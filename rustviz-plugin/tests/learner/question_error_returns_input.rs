#[derive(Debug)]
enum NameError {
    Empty,
    TooLong(String),
}

fn validate(name: String) -> Result<String, NameError> {
    if name.is_empty() {
        Err(NameError::Empty)
    } else if name.len() > 8 {
        Err(NameError::TooLong(name))
    } else {
        Ok(name)
    }
}

fn register(users: &mut Vec<String>, name: String) -> Result<usize, NameError> {
    let name = validate(name)?;
    users.push(name);
    Ok(users.len())
}

fn main() {
    let mut users = Vec::new();
    if let Err(problem) = register(&mut users, String::from("Bartholomew")) {
        println!("{problem:?}");
    }
    println!("{}", users.len());
}
