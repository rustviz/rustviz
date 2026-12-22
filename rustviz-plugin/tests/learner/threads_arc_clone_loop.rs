use std::sync::Arc;
use std::thread;

fn main() {
    let menu = Arc::new(vec![String::from("soup"), String::from("pie")]);
    let mut waiters = Vec::new();
    for table in 1..=2 {
        let copy = Arc::clone(&menu);
        waiters.push(thread::spawn(move || {
            println!("table {table}: {}", copy[0]);
        }));
    }
    for waiter in waiters {
        waiter.join().unwrap();
    }
    println!("{}", menu.len());
}
