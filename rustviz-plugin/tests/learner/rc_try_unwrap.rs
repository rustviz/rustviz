use std::rc::Rc;

fn main() {
    let shared = Rc::new(String::from("report"));
    let other = Rc::clone(&shared);
    println!("{}", other);
    drop(other);
    match Rc::try_unwrap(shared) {
        Ok(text) => println!("got {}", text),
        Err(still_shared) => println!("shared {}", still_shared),
    }
}
