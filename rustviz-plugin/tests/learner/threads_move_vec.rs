use std::thread;

fn main() {
    let numbers = vec![1, 2, 3];
    let label = String::from("sum");
    let handle = thread::spawn(move || {
        let mut total = 0;
        for n in &numbers {
            total += n;
        }
        total
    });
    match handle.join() {
        Ok(total) => println!("{} {}", label, total),
        Err(_) => println!("thread panicked"),
    }
}
