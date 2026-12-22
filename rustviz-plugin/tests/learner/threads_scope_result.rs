use std::thread;

fn main() {
    let text = String::from("a bee sees");
    let count = thread::scope(|s| {
        let handle = s.spawn(|| text.matches('e').count());
        handle.join().unwrap()
    });
    if count > 3 {
        println!("many");
    }
    println!("{} in {}", count, text);
}
