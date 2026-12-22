fn sum(numbers: &[i32]) -> i32 {
    match numbers.split_first() {
        Some((first, rest)) => first + sum(rest),
        None => 0,
    }
}

fn main() {
    let numbers = vec![2, 3, 5];
    println!("{}", sum(&numbers));
}
