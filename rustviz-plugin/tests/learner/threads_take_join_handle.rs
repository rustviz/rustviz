use std::thread::{self, JoinHandle};

struct Worker {
    name: String,
    handle: Option<JoinHandle<u32>>,
}
impl Worker {
    fn finish(&mut self) -> u32 {
        if let Some(handle) = self.handle.take() {
            println!("joining {}", self.name);
            return handle.join().unwrap();
        }
        0
    }
}

fn main() {
    let handle = thread::spawn(|| 42);
    let mut worker = Worker { name: String::from("w1"), handle: Some(handle) };
    let result = worker.finish();
    println!("{result} {}", worker.finish());
}
