fn main() {
    let scores = [Some(4), Some(11), None, Some(70)];
    let mut total = 0;
    for score in scores {
        let points = match score {
            Some(p) if p < 5 => continue,
            Some(p) if p > 50 => 50,
            Some(p) => p,
            None => continue,
        };
        total += points;
    }
    println!("{total}");
}
