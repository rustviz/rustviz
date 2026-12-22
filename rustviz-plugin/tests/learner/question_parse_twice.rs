use std::num::ParseIntError;
fn total(a: &str, b: &str) -> Result<i32, ParseIntError> {
    let first = a.parse::<i32>()?;
    let second = b.parse::<i32>()?;
    let sum = first + second;
    Ok(sum)
}
fn main() {
    let input = String::from("7");
    match total(&input, "x") {
        Ok(n) => println!("{n}"),
        Err(e) => println!("bad: {e}"),
    }
    println!("{input}");
}
