fn main() {
    let words = vec![String::from("fig"), String::from("banana")];
    let longest = words.iter().max_by_key(|w| w.len());
    let shortest = words.iter().min_by_key(|w| w.len());
    match (longest, shortest) {
        (Some(long), Some(short)) => println!("{long} {short}"),
        _ => println!("no words"),
    }
    let total = words.iter().fold(0, |sum, w| sum + w.len());
    let moved = words;
    println!("{total} {}", moved.len());
}
