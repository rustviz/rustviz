fn main() {
    let mut scores = vec![10, 30, 50];
    for score in [30, 40] {
        match scores.binary_search(&score) {
            Ok(place) => println!("{score} is already at {place}"),
            Err(place) => scores.insert(place, score),
        }
    }
    if let Some(highest) = scores.last_mut() {
        *highest += 1;
    }
    println!("{scores:?}");
}
