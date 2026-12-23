fn largest(numbers: &mut [i32]) -> &mut i32 {
    let mut best = 0;
    for index in 1..numbers.len() {
        if numbers[index] > numbers[best] {
            best = index;
        }
    }
    &mut numbers[best]
}

fn main() {
    let mut heights = vec![150, 182, 171];

    let tallest = largest(&mut heights);
    println!("Tallest: {}", tallest);
    *tallest = 0;

    println!("After reset: {:?}", heights);
}
