fn sum(numbers: &[i32]) -> i32 {
    match numbers {
        [] => 0,
        [only] => *only,
        [first, rest @ ..] => first + sum(rest),
    }
}

fn main() {
    let numbers = vec![1, 2, 3, 4];
    let total = sum(&numbers);
    let tail = sum(&numbers[1..]);
    println!("{total} {tail}");
    let boxed = numbers.into_boxed_slice();
    println!("{}", boxed.len());
}
