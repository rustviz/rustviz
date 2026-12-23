use std::num::ParseIntError;

fn parse_all(words: &[&str]) -> Result<Vec<i32>, ParseIntError> {
    words.iter().map(|word| word.parse::<i32>()).collect()
}

fn sum_line(line: &str) -> Result<i32, ParseIntError> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let numbers = parse_all(&words)?;
    let sum = numbers.iter().sum();
    Ok(sum)
}

fn main() {
    let line = String::from("10 20 30");
    match sum_line(&line) {
        Ok(sum) => println!("The sum of '{}' is {}", line, sum),
        Err(e) => println!("Error: {}", e),
    }
    if sum_line("10 x").is_err() {
        println!("The second line is wrong");
    }
}
