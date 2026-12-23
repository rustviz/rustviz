fn parse_two(mut texts: Vec<String>) -> Result<Vec<u32>, std::num::ParseIntError> {
    let mut numbers = Vec::new();
    while let Some(text) = texts.pop() {
        let number = text.parse()?;
        numbers.push(number);
        println!("{text} is a number");
    }
    Ok(numbers)
}
