async fn read_number(text: &str) -> Result<i32, std::num::ParseIntError> {
    let trimmed = text.trim();
    let number = trimmed.parse::<i32>()?;
    Ok(number)
}

async fn add(left: String, right: String) -> Result<i32, std::num::ParseIntError> {
    let a = read_number(&left).await?;
    drop(left);
    let b = read_number(&right).await?;
    Ok(a + b)
}

fn main() {
    let left = String::from("1");
    let sum = add(left, String::from("2"));
    println!("{}", std::mem::size_of_val(&sum));
}
