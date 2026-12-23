fn find_even(numbers: &[i32]) -> Option<i32> {
    let mut found = None;
    for number in numbers {
        if number % 2 == 0 && found.is_none() {
            found = Some(*number);
        }
    }
    println!("{found:?}");
    found
}
