fn check(card: String, code: &str) -> Result<u32, std::num::ParseIntError> {
    let number = code.parse::<u32>()?;
    if number == 0 {
        drop(card);
        println!("card destroyed");
    } else {
        println!("{card} is fine");
    }
    Ok(number)
}
