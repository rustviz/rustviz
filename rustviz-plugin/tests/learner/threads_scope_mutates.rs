use std::thread;

fn main() {
    let mut numbers = vec![3, 1, 2];
    if numbers.len() > 2 {
        thread::scope(|s| {
            s.spawn(|| numbers.sort());
        });
        println!("sorted");
    }
    println!("{numbers:?}");
}
