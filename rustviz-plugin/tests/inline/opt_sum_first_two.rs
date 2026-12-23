fn sum_first_two(numbers: &[i32]) -> Option<i32> {
    let first = numbers.get(0)?;
    let second = numbers.get(1)?;
    Some(first + second)
}

fn main() {
    let many = vec![5, 6, 7];
    let few = vec![5];

    let result = sum_first_two(&many);
    if let Some(sum) = result {
        println!("The sum is {}", sum);
    }

    let result = sum_first_two(&few);
    println!("With too few numbers: {:?}", result);
    println!("With a default: {}", result.unwrap_or(0));
}
