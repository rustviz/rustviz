fn count_if<F>(numbers: &[i32], condition: F) -> usize
where
    F: Fn(i32) -> bool,
{
    let mut count = 0;
    for number in numbers {
        if condition(*number) {
            count += 1;
        }
    }
    count
}

fn main() {
    let numbers = vec![3, 8, 12, 5, 20];
    let limit = 10;
    let big = count_if(&numbers, |n| n > limit);
    let even = count_if(&numbers, |n| n % 2 == 0);
    println!("{} numbers are above {}", big, limit);
    println!("{} of {} numbers are even", even, numbers.len());
}
