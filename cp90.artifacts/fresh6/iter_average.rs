fn average(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let sum: f64 = values.iter().sum();
    Some(sum / values.len() as f64)
}

fn main() {
    let temperatures = vec![18.5, 21.0, 19.5];
    match average(&temperatures) {
        Some(value) => println!("Average: {:.1}", value),
        None => println!("No values"),
    }

    let warm: Vec<f64> = temperatures.into_iter().filter(|t| *t > 19.0).collect();
    if let Some(value) = average(&warm) {
        println!("Average of the warm days: {:.1}", value);
    }
}
