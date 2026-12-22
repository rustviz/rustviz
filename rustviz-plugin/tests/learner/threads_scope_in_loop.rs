use std::thread;

fn main() {
    let words = vec![String::from("to"), String::from("be")];
    let mut total = 0;
    for round in 1..=2 {
        thread::scope(|s| {
            s.spawn(|| println!("round {round}: {}", words.len()));
        });
        total += round;
    }
    println!("{total} {words:?}");
}
