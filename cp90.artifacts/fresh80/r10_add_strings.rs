fn add(left: &str, right: &str) -> Result<i32, std::num::ParseIntError> {
    let a = left.parse::<i32>()?;
    let b = right.parse::<i32>()?;
    Ok(a + b)
}

fn main() {
    match add("12", "30") {
        Ok(sum) => println!("Sum: {}", sum),
        Err(error) => println!("Error: {}", error),
    }

    let second = add("12", "thirty");
    println!("Failed: {}", second.is_err());
}
