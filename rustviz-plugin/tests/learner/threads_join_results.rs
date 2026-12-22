use std::thread;

fn main() {
    let parts = vec![vec![1, 2], vec![3], vec![4, 5]];
    let mut handles = Vec::new();
    for part in parts {
        let handle = thread::spawn(move || part.iter().sum::<i32>());
        handles.push(handle);
    }
    let mut total = 0;
    for handle in handles {
        match handle.join() {
            Ok(sum) => total += sum,
            Err(_) => println!("a worker panicked"),
        }
    }
    println!("{total}");
}
