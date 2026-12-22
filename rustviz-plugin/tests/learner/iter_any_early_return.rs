fn check(scores: Vec<i32>) -> Vec<i32> {
    if scores.iter().any(|score| *score < 0) {
        return Vec::new();
    }
    scores
}

fn main() {
    let scores = check(vec![3, 8]);
    println!("{scores:?}");
}
