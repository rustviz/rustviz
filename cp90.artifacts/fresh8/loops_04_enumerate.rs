fn main() {
    let mut scores = [55, 80, 42, 91];

    let mut best = 0;
    for (i, score) in scores.iter().enumerate() {
        if *score > scores[best] {
            best = i;
        }
    }
    println!("best score {} at position {}", scores[best], best);

    for i in 0..scores.len() {
        if scores[i] < 50 {
            scores[i] = 50;
        }
    }

    for score in &scores {
        print!("{} ", score);
    }
    println!();
}
