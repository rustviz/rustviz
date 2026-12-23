fn double(text: Option<String>) -> Result<i32, std::num::ParseIntError> {
    let number = match text {
        Some(text) => text.parse::<i32>()?,
        None => 1,
    };
    Ok(number * 2)
}
