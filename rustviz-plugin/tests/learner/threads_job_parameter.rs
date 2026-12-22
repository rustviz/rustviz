use std::thread::{self, JoinHandle};

fn in_background<F>(job: F) -> JoinHandle<usize>
where
    F: FnOnce() -> usize + Send + 'static,
{
    println!("starting");
    thread::spawn(job)
}

fn main() {
    let essay = String::from("to be or not");
    let title = String::from("Hamlet");
    let handle = in_background(move || essay.split(' ').count());
    match handle.join() {
        Ok(words) => println!("{title}: {words} words"),
        Err(_) => println!("{title} failed"),
    }
}
