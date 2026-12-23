fn largest(numbers: &[i32]) -> &i32 {
    let mut best = &numbers[0];
    for number in numbers {
        if number > best {
            best = number;
        }
    }
    best
}

fn main() {
    let numbers = vec![12, 45, 7, 89, 23];
    let best = largest(&numbers);
    println!("The largest number is {}", best);

    let mut sorted = numbers.clone();
    sorted.sort();
    println!("Sorted: {:?}", sorted);
    println!("Original: {:?}", numbers);
}
