fn retry(mut attempt: impl FnMut(u32) -> Result<String, String>) -> Result<String, String> {
    for number in 1..3 {
        if let Ok(done) = attempt(number) {
            return Ok(done);
        }
    }
    attempt(3)
}

fn main() {
    let mut errors = Vec::new();
    let result = retry(|number| {
        if number < 3 {
            errors.push(number);
            return Err(format!("try {number} failed"));
        }
        Ok(String::from("connected"))
    });
    match result {
        Ok(message) => println!("{message} after {errors:?}"),
        Err(message) => println!("{message}"),
    }
}
