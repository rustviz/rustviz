// Fixed error[E0373]: closure may outlive the current function
use std::thread;

fn main() {
    let mut workers = Vec::new();
    for id in 1..=3 {
        let job = format!("job {id}");
        workers.push(thread::spawn(move || {
            if id == 2 {
                return 0;
            }
            println!("{job}");
            job.len()
        }));
    }
    let mut letters = 0;
    for worker in workers {
        letters += worker.join().unwrap();
    }
    println!("{letters}");
}
