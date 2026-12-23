fn average(numbers: &[f64]) -> f64 {
    let mean;
    let mut sum = 0.0;
    for number in numbers {
        let part;
        part = number / 2.0;
        sum += part;
    }
    mean = sum / numbers.len() as f64;
    println!("half the mean is {mean}");
    mean
}
