use std::collections::HashMap;

fn main() {
    let mut scores = HashMap::new();
    scores.insert("red", 10);
    scores.insert("blue", 5);
    let red = scores.get("red").copied().unwrap_or(0);
    let best = match scores.get("green") {
        Some(score) => score,
        None => &red,
    };
    println!("{best}");
    scores.insert("green", red + 1);
    println!("{:?}", scores.get("green"));
}
