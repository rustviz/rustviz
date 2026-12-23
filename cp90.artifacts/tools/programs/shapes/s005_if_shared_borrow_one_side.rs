fn main() {
    let mut scores = vec![70, 85, 92];
    let best = &scores[2];
    if *best > 90 {
        println!("great: {best}");
    }
    scores.push(60);
    println!("{}", scores.len());
}
