use std::thread;

fn main() {
    let names = vec![String::from("ann"), String::from("bo")];
    let mut handles = Vec::new();
    for name in names {
        let handle = thread::spawn(move || {
            println!("hello {}", name);
            name.len()
        });
        handles.push(handle);
    }
    let mut letters = 0;
    for handle in handles {
        letters += handle.join().unwrap();
    }
    println!("{}", letters);
}
