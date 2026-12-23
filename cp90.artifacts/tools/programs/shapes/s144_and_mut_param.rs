fn remove_zero(numbers: &mut Vec<i32>) {
    if !numbers.is_empty() && numbers[0] == 0 {
        numbers.remove(0);
    }
    if numbers.is_empty() || numbers.len() > 5 {
        numbers.clear();
        numbers.push(1);
    }
    println!("{numbers:?}");
}
