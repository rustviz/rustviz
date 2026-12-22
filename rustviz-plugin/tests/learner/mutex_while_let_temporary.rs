use std::sync::Mutex;

fn main() {
    let queue = Mutex::new(vec![1, 2, 3]);
    let mut done = 0;
    while let Some(job) = queue.lock().unwrap().pop() {
        if job == 2 {
            continue;
        }
        done += job;
    }
    if let Ok(jobs) = queue.lock() {
        println!("{} {}", done, jobs.len());
    };
}
