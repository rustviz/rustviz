use std::thread;

fn main() {
    let letter = String::from("dear");
    let send = letter.len() > 3;
    if send {
        let courier = thread::spawn(move || println!("{letter}"));
        courier.join().unwrap();
        return;
    }
    println!("kept {letter}");
}
