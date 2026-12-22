use std::mem;
#[derive(Debug)]
enum Door {
    Open,
    Locked(String),
}
fn main() {
    let mut door = Door::Locked(String::from("1234"));
    let before = mem::replace(&mut door, Door::Open);
    if let Door::Locked(code) = before {
        println!("code was {code}");
    }
    println!("{door:?}");
}
