use std::thread;

fn main() {
    let mut scores = vec![30, 10, 20];
    scores.push(5);
    let handle = thread::spawn(move || {
        scores.sort();
        let lowest = scores[0];
        (scores, lowest)
    });
    println!("sorting...");
    let (scores, lowest) = handle.join().unwrap();
    println!("{scores:?}, lowest {lowest}");
}
