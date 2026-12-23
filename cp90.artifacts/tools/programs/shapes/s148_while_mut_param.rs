fn shrink(numbers: &mut Vec<i32>, limit: usize) {
    while numbers.len() > limit {
        if numbers[0] < 0 {
            numbers.remove(0);
        } else {
            numbers.pop();
        }
    }
    println!("{numbers:?}");
}
