use std::thread;

fn main() {
    let names = vec![String::from("north"), String::from("south"), String::from("east")];
    let mut handles = Vec::new();

    for name in names {
        let handle = thread::spawn(move || {
            println!("Checking {}", name);
            name.len()
        });
        handles.push(handle);
    }

    let mut total = 0;
    for handle in handles {
        let length = handle.join().unwrap();
        total += length;
    }
    println!("{} letters", total);
}
