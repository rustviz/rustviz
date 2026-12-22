use std::thread;

fn main() {
    let mut scores = vec![3, 9, 4];
    let mut best = 0;
    thread::scope(|s| {
        s.spawn(|| println!("count {}", scores.len()));
        s.spawn(|| {
            for n in &scores {
                if *n > best {
                    best = *n;
                }
            }
        });
    });
    scores.push(best);
    println!("{:?}", scores);
}
