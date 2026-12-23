fn average_owned(scores: Vec<f64>) -> (Vec<f64>, f64) {
    let sum: f64 = scores.iter().sum();
    let average = sum / scores.len() as f64;
    (scores, average)
}

fn average_borrowed(scores: &Vec<f64>) -> f64 {
    let sum: f64 = scores.iter().sum();
    sum / scores.len() as f64
}

fn main() {
    let scores = vec![1.0, 2.5, 4.0];
    let (mut scores, first) = average_owned(scores);
    println!("average: {}", first);

    scores.push(5.5);
    let second = average_borrowed(&scores);
    println!("average of {} scores: {}", scores.len(), second);
}
