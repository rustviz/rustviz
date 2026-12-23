fn evens(limit: u32) -> Vec<u32> {
    let mut found = Vec::new();
    for number in 1..=limit {
        if number % 2 == 0 {
            found.push(number);
        }
    }
    found
}

fn main() {
    let mut numbers = evens(10);
    println!("{:?}", numbers);

    while let Some(number) = numbers.pop() {
        println!("Removed {}", number);
    }
    println!("Empty: {}", numbers.is_empty());
}
