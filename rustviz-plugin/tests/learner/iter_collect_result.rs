fn parse_all(items: &[&str]) -> Result<Vec<i32>, std::num::ParseIntError> {
    let numbers: Result<Vec<i32>, _> = items.iter().map(|s| s.parse::<i32>()).collect();
    let mut numbers = numbers?;
    numbers.reverse();
    Ok(numbers)
}

fn main() {
    let items = ["1", "2", "x"];
    let result = parse_all(&items);
    match result {
        Ok(numbers) => println!("{:?}", numbers),
        Err(error) => println!("error: {error}"),
    }
}
