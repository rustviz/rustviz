use std::thread;

fn main() {
    let numbers = vec![3, 5, 8, 13];
    let label = String::from("sum");

    let copy = numbers.clone();
    let handle = thread::spawn(move || {
        let total: i32 = copy.iter().sum();
        total
    });

    println!("Working on {:?}", numbers);

    match handle.join() {
        Ok(total) => println!("The {} is {}", label, total),
        Err(_) => println!("The thread failed"),
    }
}
