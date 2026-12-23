fn main() {
    let mut scores = Vec::new();
    scores.push(70);
    scores.push(95);
    scores.push(82);
    scores.sort();
    let scores = scores;

    let highest = match scores.last() {
        Some(score) => *score,
        None => 0,
    };
    let average = {
        let mut sum = 0;
        for score in &scores {
            sum += score;
        }
        sum / scores.len()
    };
    println!("{:?}: highest {}, average {}", scores, highest, average);
}
