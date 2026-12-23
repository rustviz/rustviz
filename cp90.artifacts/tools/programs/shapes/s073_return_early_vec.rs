fn average(values: Vec<f64>) -> f64 {
    let count = values.len();
    if count == 0 {
        return 0.0;
    }
    let sum: f64 = values.iter().sum();
    sum / count as f64
}
