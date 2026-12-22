#[derive(Debug)]
enum AppError {
    Parse(String),
    Negative(i32),
}
fn age(text: &str) -> Result<i32, AppError> {
    let n = text.parse::<i32>().map_err(|e| AppError::Parse(e.to_string()))?;
    if n < 0 {
        return Err(AppError::Negative(n));
    }
    Ok(n)
}
fn main() {
    let r = age("-4");
    if let Err(AppError::Negative(n)) = &r {
        println!("negative {n}");
    }
    println!("{r:?}");
}
