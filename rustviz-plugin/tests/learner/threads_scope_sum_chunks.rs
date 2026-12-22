use std::thread;

fn main() {
    let prices = vec![4, 8, 15, 16, 23];
    let discount = 1;
    let total: i32 = thread::scope(|s| {
        let mut workers = Vec::new();
        for part in prices.chunks(2) {
            workers.push(s.spawn(move || part.iter().map(|p| p - discount).sum::<i32>()));
        }
        workers.into_iter().map(|worker| worker.join().unwrap()).sum()
    });
    println!("{total} for {} items", prices.len());
}
