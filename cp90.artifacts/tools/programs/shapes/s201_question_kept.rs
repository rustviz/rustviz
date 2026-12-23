fn differences(texts: &[&str]) -> Result<Vec<i32>, std::num::ParseIntError> {
    let mut previous = 0;
    let mut steps = Vec::new();
    for text in texts {
        let number = text.parse::<i32>()?;
        steps.push(number - previous);
        previous = number;
    }
    println!("last {previous}");
    Ok(steps)
}
