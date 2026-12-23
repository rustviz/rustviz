fn parse(line: String) -> Result<i32, std::num::ParseIntError> {
    let word = line.trim();
    let n: i32 = word.parse()?;
    drop(line);
    Ok(n)
}
