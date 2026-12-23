use std::num::ParseIntError;

fn read_numbers(line: &str) -> Result<Vec<i32>, ParseIntError> {
    let mut numbers = Vec::new();
    for word in line.split(',') {
        let number = word.trim().parse::<i32>()?;
        numbers.push(number);
    }
    Ok(numbers)
}

fn main() {
    let good = "4, 8, 15";
    let bad = "4, eight, 15";

    let numbers = read_numbers(good);
    println!("{:?}", numbers);

    match read_numbers(bad) {
        Ok(list) => println!("Got {} numbers", list.len()),
        Err(error) => println!("Could not read '{}': {}", bad, error),
    }
}
