fn main() {
    let mut scores = vec![72, 85, 91];
    let first = &scores[0];
    println!("First score: {}", first);

    scores.push(64);
    let last = &scores[scores.len() - 1];
    println!("Last score: {}", last);

    let total: i32 = scores.iter().sum();
    println!("Total: {}", total);
}
