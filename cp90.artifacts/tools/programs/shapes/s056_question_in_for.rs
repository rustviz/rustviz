fn parse_all(texts: &[&str]) -> Result<Vec<i32>, std::num::ParseIntError> {
    let mut numbers = Vec::new();
    for text in texts {
        let number = text.parse::<i32>()?;
        numbers.push(number);
    }
    Ok(numbers)
}
