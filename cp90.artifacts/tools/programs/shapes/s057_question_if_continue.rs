fn sum_positive(texts: &[&str]) -> Result<i32, std::num::ParseIntError> {
    let mut used = Vec::new();
    for text in texts {
        let number = text.parse::<i32>()?;
        if number < 0 {
            continue;
        }
        used.push(number);
    }
    Ok(used.iter().sum())
}
