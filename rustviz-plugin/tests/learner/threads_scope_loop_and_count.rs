// Fixed error[E0373]: closure may outlive the current function
use std::thread;

fn main() {
    let mut rooms = vec![String::from("hall"), String::from("attic")];
    let warm = 21;
    thread::scope(|s| {
        s.spawn(|| {
            for room in &rooms {
                println!("{room}: {warm}");
            }
        });
        s.spawn(|| println!("{} rooms", rooms.len()));
    });
    rooms.push(String::from("cellar"));
    println!("{rooms:?}");
}
