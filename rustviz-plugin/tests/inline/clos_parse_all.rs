fn parse_all(inputs: &[&str]) -> Result<Vec<i32>, String> {
    inputs
        .iter()
        .map(|input| input.parse::<i32>().map_err(|_| format!("'{}' is not a number", input)))
        .collect()
}

fn main() {
    let good = ["1", "20", "300"];
    let bad = ["4", "five"];

    match parse_all(&good) {
        Ok(numbers) => {
            let sum = numbers.iter().fold(0, |sum, number| sum + number);
            println!("Sum of {:?} is {}", numbers, sum);
        }
        Err(message) => println!("{}", message),
    }

    if let Err(message) = parse_all(&bad) {
        println!("{}", message);
    }
}
