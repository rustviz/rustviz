fn add_all(numbers: &[i32]) -> Option<i32> {
    let mut sum = 0;
    for number in numbers {
        if *number == 0 {
            continue;
        }
        if *number < 0 {
            return None;
        }
        sum += number;
    }
    Some(sum)
}
