fn smooth(values: &[i32]) -> Vec<i32> {
    let mut last = 0;
    let mut result = Vec::new();
    for value in values {
        if *value > last + 5 || *value < last - 5 {
            println!("jump at {value}");
        } else {
            last = *value;
        }
        result.push(last);
    }
    result
}
