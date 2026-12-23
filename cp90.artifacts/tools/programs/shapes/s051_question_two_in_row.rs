use std::num::ParseIntError;

fn add(first: String, second: String) -> Result<i32, ParseIntError> {
    let a = first.trim().parse::<i32>()?;
    let b = second.trim().parse::<i32>()?;
    println!("{first} + {second}");
    Ok(a + b)
}
