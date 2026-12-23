fn double_last(numbers: &mut Vec<i32>) -> i32 {
    let Some(last) = numbers.last_mut() else {
        numbers.push(1);
        return 1;
    };
    *last *= 2;
    let doubled = *last;
    numbers.push(doubled);
    doubled
}
