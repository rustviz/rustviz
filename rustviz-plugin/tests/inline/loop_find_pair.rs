fn find_pair(numbers: &[i32], target: i32) -> Option<(i32, i32)> {
    for i in 0..numbers.len() {
        for j in i + 1..numbers.len() {
            if numbers[i] + numbers[j] == target {
                return Some((numbers[i], numbers[j]));
            }
        }
    }
    None
}

fn main() {
    let numbers = vec![2, 9, 4, 11, 7];
    let pair = find_pair(&numbers, 15);
    match pair {
        Some((a, b)) => println!("{} + {} = 15", a, b),
        None => println!("No pair found"),
    }
}
