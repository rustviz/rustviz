fn largest(numbers: &[i32]) -> &i32 {
    let mut largest = &numbers[0];
    for number in numbers {
        if number > largest {
            largest = number;
        }
    }
    largest
}

fn main() {
    let mut scores = vec![31, 58, 12, 44];
    let best = largest(&scores);
    println!("Best score so far: {}", best);

    scores.push(73);
    let best = largest(&scores);
    println!("Best score at the end: {}", best);
}
