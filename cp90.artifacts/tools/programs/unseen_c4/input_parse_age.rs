fn parse_age(line: &str) -> Result<u8, String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err(String::from("Please enter something"));
    }
    match trimmed.parse::<u8>() {
        Ok(age) => Ok(age),
        Err(_) => Err(format!("'{}' is not a valid age", trimmed)),
    }
}

fn main() {
    let lines = ["31\n", "  \n", "abc\n"];
    for line in lines {
        match parse_age(line) {
            Ok(age) => println!("You are {} years old", age),
            Err(message) => println!("{}", message),
        }
    }
}
