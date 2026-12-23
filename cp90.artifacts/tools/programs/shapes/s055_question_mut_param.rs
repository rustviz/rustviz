fn read_age(ages: &mut Vec<u32>, text: &str) -> Result<(), std::num::ParseIntError> {
    let age = text.parse()?;
    ages.push(age);
    println!("{} ages", ages.len());
    Ok(())
}
