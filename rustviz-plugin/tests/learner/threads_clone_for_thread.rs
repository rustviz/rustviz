// Fixed error[E0373]: closure may outlive the current function
use std::thread;

fn main() {
    let title = String::from("backup");
    let for_thread = title.clone();
    let worker = thread::spawn(move || {
        println!("{for_thread} running");
        for_thread + ".zip"
    });
    println!("waiting for {title}");
    match worker.join() {
        Ok(file) => println!("wrote {file}"),
        Err(_) => println!("{title} failed"),
    }
}
