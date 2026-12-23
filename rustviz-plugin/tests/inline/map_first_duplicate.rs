use std::collections::HashMap;

fn first_duplicate(numbers: &[i32]) -> Option<(usize, usize)> {
    let mut seen = HashMap::new();
    for (index, number) in numbers.iter().enumerate() {
        if let Some(earlier) = seen.get(number) {
            return Some((*earlier, index));
        }
        seen.insert(number, index);
    }
    None
}

fn main() {
    let numbers = vec![4, 8, 15, 8, 23];
    let result = first_duplicate(&numbers);
    if let Some((first, second)) = result {
        println!("{} is at {} and at {}", numbers[first], first, second);
    } else {
        println!("All numbers are different");
    }
}
