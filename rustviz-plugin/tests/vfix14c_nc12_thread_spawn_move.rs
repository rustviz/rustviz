use std::thread;

fn main() {
    let data = vec![1, 2, 3];
    let name = String::from("worker");
    let handle = thread::spawn(move || {
        let total: i32 = data.iter().sum();
        format!("{} summed {}", name, total)
    });
    let report = handle.join().unwrap();
    println!("{}", report);
}
